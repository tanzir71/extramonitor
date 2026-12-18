//! H.264 through the system FFmpeg: libx264 in software, or a V4L2 mem2mem
//! hardware encoder. Capture hands us 4-byte RGB pixels in the compositor's
//! byte order ([`PixelFormat`]); swscale converts them to the encoder's
//! 4:2:0 format with BT.709 limited-range coefficients, which the
//! stream's VUI announces so the receiver converts back the same way
//! ([`Converter`], in parallel bands).

use std::collections::VecDeque;
use std::sync::Once;
use std::time::Instant;

use anyhow::{Context as _, Result, anyhow, bail};
use ff::format::Pixel;
use ff::util::color;
use ffmpeg_next as ff;
use opendisplay_proto::video::{AccessUnit, NalType, access_units, nal_units};

use super::convert::{Converter, band_count};
use super::stage::{YuvFrame, new_video};
use super::{Encoded, EncoderSettings};
use crate::backend::PixelFormat;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Vaapi,
    Nvenc,
    X264,
    V4l2m2m,
}

/// Detect whether the primary DRM GPU is Intel (`0x8086`) so VA-API tries `low_power=1` first.
fn is_intel_gpu() -> bool {
    if let Ok(entries) = std::fs::read_dir("/sys/class/drm") {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("card") && !name.contains('-') {
                if let Ok(v) = std::fs::read_to_string(e.path().join("device/vendor")) {
                    if v.trim().eq_ignore_ascii_case("0x8086") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// First available DRM render node (e.g. `/dev/dri/renderD128`) for VA-API.
pub fn vaapi_render_node() -> Option<String> {
    if let Ok(entries) = std::fs::read_dir("/dev/dri") {
        let mut nodes: Vec<String> = entries
            .flatten()
            .filter_map(|e| {
                let n = e.file_name().to_string_lossy().to_string();
                n.starts_with("renderD").then(|| format!("/dev/dri/{n}"))
            })
            .collect();
        nodes.sort();
        return nodes.into_iter().next();
    }
    None
}

struct VaapiHw {
    hw_frames_ctx: *mut ff::ffi::AVBufferRef,
}

// SAFETY: AVBufferRef is reference-counted and owned exclusively by this encoder instance.
unsafe impl Send for VaapiHw {}

impl Drop for VaapiHw {
    fn drop(&mut self) {
        unsafe {
            if !self.hw_frames_ctx.is_null() {
                ff::ffi::av_buffer_unref(&mut self.hw_frames_ctx);
            }
        }
    }
}

pub struct FfmpegEncoder {
    enc: ff::encoder::Video,
    convert: Converter,
    yuv: ff::frame::Video,
    vaapi: Option<VaapiHw>,
    pts: i64,
    /// Capture instants of frames handed to the encoder, by pts. A hardware
    /// encoder may return a packet one call late.
    in_flight: VecDeque<(i64, Instant, Instant)>,
    /// Parameter sets from the last IDR, prepended to any IDR that arrives
    /// without them (§5.1). x264 repeats them itself; V4L2/VA-API drivers vary.
    param_sets: Vec<u8>,
}

static INIT: Once = Once::new();

fn init() {
    INIT.call_once(|| {
        let _ = ff::init();
        // FFmpeg's own log is noise next to ours (v4l2m2m probing in
        // particular logs every device it rejects).
        ff::util::log::set_level(ff::util::log::Level::Fatal);
    });
}

impl FfmpegEncoder {
    /// `width`/`height` are already even.
    pub fn new(kind: Kind, width: u32, height: u32, s: EncoderSettings) -> Result<Self> {
        init();
        let name = match kind {
            Kind::Vaapi => "h264_vaapi",
            Kind::Nvenc => "h264_nvenc",
            Kind::X264 => "libx264",
            Kind::V4l2m2m => "h264_v4l2m2m",
        };
        let codec = ff::encoder::find_by_name(name)
            .ok_or_else(|| anyhow!("this FFmpeg build has no {name}"))?;
        let sw_format = pick_format(&codec, kind);

        if kind == Kind::Vaapi {
            let intel = is_intel_gpu();
            // On Intel try low_power=1 first, then fall back to normal VA-API (`04-ENGINE.md`)
            if intel {
                if let Ok(enc) = Self::open_vaapi(codec, width, height, s, true) {
                    return Ok(enc);
                }
            }
            return Self::open_vaapi(codec, width, height, s, false);
        }

        let mut v = ff::codec::context::Context::new_with_codec(codec)
            .encoder()
            .video()?;
        v.set_width(width);
        v.set_height(height);
        v.set_format(sw_format);
        v.set_time_base((1, 1_000_000));
        let fps = s.max_fps.round().max(1.0) as i32;
        v.set_frame_rate(Some((fps, 1)));
        v.set_max_b_frames(0);
        v.set_colorspace(color::Space::BT709);
        v.set_color_primaries(color::Primaries::BT709);
        v.set_color_transfer_characteristic(color::TransferCharacteristic::BT709);
        v.set_color_range(color::Range::MPEG);

        let mut opts = ff::Dictionary::new();
        match kind {
            Kind::Vaapi => unreachable!(),
            Kind::Nvenc => {
                // `04-ENGINE.md`: preset=p2, tune=ull, zerolatency=1, delay=0, forced-idr=1, bf=0, CBR
                v.set_bit_rate(s.bitrate_bps as usize);
                v.set_max_bit_rate(s.bitrate_bps as usize);
                v.set_gop(32_767);
                unsafe { (*v.as_mut_ptr()).rc_buffer_size = (s.bitrate_bps / 4) as i32 };
                opts.set("preset", "p2");
                opts.set("tune", "ull");
                opts.set("zerolatency", "1");
                opts.set("delay", "0");
                opts.set("forced-idr", "1");
                opts.set("rc", "cbr");
                opts.set("no-scenecut", "1");
                opts.set("repeat-headers", "1");
            }
            Kind::X264 => {
                // Quality-targeted with a VBV cap: a static desktop costs
                // almost nothing, motion is held to the bitrate, and a
                // quarter-second buffer keeps one frame from stalling the link.
                let kbps = (s.bitrate_bps / 1000).max(500);
                v.set_max_bit_rate(s.bitrate_bps as usize);
                // SAFETY: plain field write on a context we own and have not opened.
                unsafe { (*v.as_mut_ptr()).rc_buffer_size = (s.bitrate_bps / 4) as i32 };
                opts.set("preset", "superfast");
                opts.set("tune", "zerolatency");
                opts.set("crf", "21");
                // A pict_type of I becomes an IDR, not a recovery-point I frame.
                opts.set("forced-idr", "1");
                // §5.3: keyframes only on demand.
                opts.set(
                    "x264-params",
                    &format!(
                        "keyint=infinite:scenecut=0:vbv-maxrate={kbps}:vbv-bufsize={}",
                        kbps / 4
                    ),
                );
                if s.threads > 0 {
                    opts.set("threads", &s.threads.to_string());
                }
            }
            Kind::V4l2m2m => {
                v.set_bit_rate(s.bitrate_bps as usize);
                // The longest GOP drivers accept without complaint; IDRs are
                // forced on demand anyway.
                v.set_gop(32_767);
            }
        }
        let enc = v
            .open_with(opts)
            .with_context(|| format!("opening {name} at {width}x{height}"))?;

        let convert = Converter::new(width, height, sw_format, band_count(height, s.threads))?;

        let yuv = new_video(sw_format, width, height);

        Ok(Self {
            enc,
            convert,
            yuv,
            vaapi: None,
            pts: 0,
            in_flight: VecDeque::new(),
            param_sets: Vec::new(),
        })
    }

    fn open_vaapi(
        codec: ff::Codec,
        width: u32,
        height: u32,
        s: EncoderSettings,
        low_power: bool,
    ) -> Result<Self> {
        let node = vaapi_render_node()
            .ok_or_else(|| anyhow!("no /dev/dri/renderD* node for VA-API"))?;
        let c_node = std::ffi::CString::new(node.as_str())?;

        let mut hw_device_ctx: *mut ff::ffi::AVBufferRef = std::ptr::null_mut();
        let rc = unsafe {
            ff::ffi::av_hwdevice_ctx_create(
                &mut hw_device_ctx,
                ff::ffi::AVHWDeviceType::AV_HWDEVICE_TYPE_VAAPI,
                c_node.as_ptr(),
                std::ptr::null_mut(),
                0,
            )
        };
        if rc < 0 || hw_device_ctx.is_null() {
            bail!("av_hwdevice_ctx_create(VAAPI, {node}) failed ({rc})");
        }

        let hw_frames_ref = unsafe { ff::ffi::av_hwframe_ctx_alloc(hw_device_ctx) };
        unsafe { ff::ffi::av_buffer_unref(&mut hw_device_ctx) };
        if hw_frames_ref.is_null() {
            bail!("av_hwframe_ctx_alloc failed");
        }
        unsafe {
            let frames = (*hw_frames_ref).data as *mut ff::ffi::AVHWFramesContext;
            (*frames).format = ff::ffi::AVPixelFormat::AV_PIX_FMT_VAAPI;
            (*frames).sw_format = ff::ffi::AVPixelFormat::AV_PIX_FMT_NV12;
            (*frames).width = width as i32;
            (*frames).height = height as i32;
            (*frames).initial_pool_size = 8;
            let init_rc = ff::ffi::av_hwframe_ctx_init(hw_frames_ref);
            if init_rc < 0 {
                let mut tmp = hw_frames_ref;
                ff::ffi::av_buffer_unref(&mut tmp);
                bail!("av_hwframe_ctx_init(VAAPI) failed ({init_rc})");
            }
        }

        let mut v = ff::codec::context::Context::new_with_codec(codec)
            .encoder()
            .video()?;
        v.set_width(width);
        v.set_height(height);
        v.set_format(Pixel::VAAPI);
        v.set_time_base((1, 1_000_000));
        let fps = s.max_fps.round().max(1.0) as i32;
        v.set_frame_rate(Some((fps, 1)));
        v.set_max_b_frames(0);
        v.set_gop(32_767);
        v.set_bit_rate(s.bitrate_bps as usize);
        v.set_max_bit_rate(s.bitrate_bps as usize);
        v.set_colorspace(color::Space::BT709);
        v.set_color_primaries(color::Primaries::BT709);
        v.set_color_transfer_characteristic(color::TransferCharacteristic::BT709);
        v.set_color_range(color::Range::MPEG);
        unsafe {
            (*v.as_mut_ptr()).rc_buffer_size = (s.bitrate_bps / 4) as i32;
            (*v.as_mut_ptr()).hw_frames_ctx = ff::ffi::av_buffer_ref(hw_frames_ref);
        }

        let mut opts = ff::Dictionary::new();
        // `04-ENGINE.md`: async_depth=1, bf=0, CBR, low_power=1 first on Intel
        opts.set("async_depth", "1");
        opts.set("rc_mode", "CBR");
        opts.set("idr_interval", "0");
        if low_power {
            opts.set("low_power", "1");
        }

        let enc = match v.open_with(opts) {
            Ok(e) => e,
            Err(e) => {
                let mut tmp = hw_frames_ref;
                unsafe { ff::ffi::av_buffer_unref(&mut tmp) };
                return Err(anyhow!(
                    "opening h264_vaapi (low_power={low_power}) at {width}x{height}: {e}"
                ));
            }
        };

        let convert = Converter::new(width, height, Pixel::NV12, band_count(height, s.threads))?;
        let yuv = new_video(Pixel::NV12, width, height);

        Ok(Self {
            enc,
            convert,
            yuv,
            vaapi: Some(VaapiHw {
                hw_frames_ctx: hw_frames_ref,
            }),
            pts: 0,
            in_flight: VecDeque::new(),
            param_sets: Vec::new(),
        })
    }

    /// The 4:2:0 format the encoder was opened with.
    pub fn format(&self) -> Pixel {
        self.yuv.format()
    }

    pub fn encode(
        &mut self,
        pixels: &[u8],
        stride: u32,
        format: PixelFormat,
        force_idr: bool,
        captured_at: Instant,
    ) -> Result<Vec<Encoded>> {
        let t0 = Instant::now();
        self.convert
            .convert(pixels, stride, format, &mut self.yuv)?;
        let mut yuv = std::mem::replace(&mut self.yuv, ff::frame::Video::empty());
        let out = self.submit(&mut yuv, force_idr, captured_at, t0);
        self.yuv = yuv;
        out
    }

    /// Encode a frame the convert stage already converted. The encoder takes
    /// a reference to its buffers, no copy; `encode_ms` then excludes the
    /// conversion.
    pub fn encode_yuv(
        &mut self,
        frame: &YuvFrame,
        force_idr: bool,
        captured_at: Instant,
    ) -> Result<Vec<Encoded>> {
        let t0 = Instant::now();
        let v = frame.video();
        if (v.format(), v.width(), v.height())
            != (self.yuv.format(), self.yuv.width(), self.yuv.height())
        {
            bail!(
                "converted frame is {:?} {}x{}, the encoder takes {:?} {}x{}",
                v.format(),
                v.width(),
                v.height(),
                self.yuv.format(),
                self.yuv.width(),
                self.yuv.height()
            );
        }
        let mut f = ff::frame::Video::empty();
        // SAFETY: both frames are valid; av_frame_ref shares the buffers by
        // reference count (pts and picture type are then set on our copy).
        if unsafe { ff::ffi::av_frame_ref(f.as_mut_ptr(), v.as_ptr()) } < 0 {
            bail!("av_frame_ref failed");
        }
        self.submit(&mut f, force_idr, captured_at, t0)
    }

    fn submit(
        &mut self,
        frame: &mut ff::frame::Video,
        force_idr: bool,
        captured_at: Instant,
        t0: Instant,
    ) -> Result<Vec<Encoded>> {
        if let Some(vaapi) = &self.vaapi {
            // Upload NV12 frame into VA-API surface before submitting to encoder
            let mut hw = ff::frame::Video::empty();
            unsafe {
                let rc = ff::ffi::av_hwframe_get_buffer(vaapi.hw_frames_ctx, hw.as_mut_ptr(), 0);
                if rc < 0 {
                    bail!("av_hwframe_get_buffer failed ({rc})");
                }
                let tr = ff::ffi::av_hwframe_transfer_data(hw.as_mut_ptr(), frame.as_ptr(), 0);
                if tr < 0 {
                    bail!("av_hwframe_transfer_data(NV12->VAAPI) failed ({tr})");
                }
            }
            hw.set_pts(Some(self.pts));
            hw.set_kind(if force_idr {
                ff::picture::Type::I
            } else {
                ff::picture::Type::None
            });
            self.enc.send_frame(&hw).context("send_frame(vaapi)")?;
        } else {
            frame.set_pts(Some(self.pts));
            frame.set_kind(if force_idr {
                ff::picture::Type::I
            } else {
                ff::picture::Type::None
            });
            self.enc.send_frame(frame).context("send_frame")?;
        }
        self.in_flight.push_back((self.pts, captured_at, t0));
        // 1/60 s apart in the time base; the encoder only needs monotonic pts.
        self.pts += 16_667;

        // Usually one packet per call; a hardware encoder can lag by one and
        // then return two. Every picture goes out: dropping a P frame would
        // corrupt the ones that reference it.
        let mut out = Vec::new();
        let mut pkt = ff::Packet::empty();
        loop {
            match self.enc.receive_packet(&mut pkt) {
                Ok(()) => {}
                Err(ff::Error::Other { errno }) if errno == ff::util::error::EAGAIN => break,
                Err(e) => return Err(e).context("receive_packet"),
            }
            let Some(data) = pkt.data() else { continue };
            let (captured_at, started) = self.take_in_flight(pkt.pts());
            if let Some(unit) = self.access_unit(data) {
                out.push(Encoded {
                    unit,
                    captured_at,
                    encode_ms: started.elapsed().as_secs_f64() * 1000.0,
                });
            }
        }
        Ok(out)
    }

    fn take_in_flight(&mut self, pts: Option<i64>) -> (Instant, Instant) {
        while let Some(&(p, cap, started)) = self.in_flight.front() {
            self.in_flight.pop_front();
            if pts.is_none_or(|t| t <= p) {
                return (cap, started);
            }
        }
        let now = Instant::now();
        (now, now)
    }

    /// One packet is one picture; normalize it to an access unit and make
    /// sure an IDR carries SPS and PPS.
    fn access_unit(&mut self, data: &[u8]) -> Option<AccessUnit> {
        let mut unit = access_units(data).pop()?;
        if unit.is_idr {
            let mut sets = Vec::new();
            for nal in nal_units(&unit.annexb) {
                if matches!(NalType::of(nal), Some(NalType::Sps | NalType::Pps)) {
                    sets.extend_from_slice(&[0, 0, 0, 1]);
                    sets.extend_from_slice(nal);
                }
            }
            if sets.is_empty() {
                if self.param_sets.is_empty() {
                    return None;
                }
                let mut with = self.param_sets.clone();
                with.extend_from_slice(&unit.annexb);
                unit.annexb = with;
            } else {
                self.param_sets = sets;
            }
        }
        Some(unit)
    }
}

/// x264 wants planar I420; V4L2 encoders usually take NV12 and sometimes
/// only that.
fn pick_format(codec: &ff::Codec, kind: Kind) -> Pixel {
    let listed: Vec<Pixel> = codec
        .video()
        .ok()
        .and_then(|v| v.formats())
        .map(|f| f.collect())
        .unwrap_or_default();
    let prefs: &[Pixel] = match kind {
        Kind::X264 => &[Pixel::YUV420P, Pixel::NV12],
        Kind::Vaapi | Kind::Nvenc | Kind::V4l2m2m => &[Pixel::NV12, Pixel::YUV420P],
    };
    prefs
        .iter()
        .copied()
        .find(|p| listed.is_empty() || listed.contains(p))
        .unwrap_or(prefs[0])
}
