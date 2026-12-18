package app.opendisplay.android.net

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotEquals
import org.junit.Test

class TlsLinkTest {
    @Test
    fun pairingNumberMatchesAndDependsOnPrints() {
        val na = ByteArray(32) { it.toByte() }
        val nt = ByteArray(32) { (it + 32).toByte() }
        val pc = ByteArray(32) { (it + 64).toByte() }
        val pt = ByteArray(32) { (it + 96).toByte() }

        val n1 = TlsLink.computeNumber(na, nt, pc, pt)
        val n2 = TlsLink.computeNumber(na, nt, pc, pt)
        assertEquals(n1, n2)
        assertEquals(5, n1.length)
        assertEquals(' ', n1[2])

        val pt2 = pt.copyOf().also { it[0] = (it[0].toInt() xor 0xFF).toByte() }
        assertNotEquals(n1, TlsLink.computeNumber(na, nt, pc, pt2))

        val c1 = TlsLink.computeCommit(na, pc, pt)
        val c2 = TlsLink.computeCommit(na.copyOf().also { it[0] = 99 }, pc, pt)
        assertEquals(32, c1.size)
        assertNotEquals(c1.toList(), c2.toList())
    }
}
