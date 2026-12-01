import example.*

object ScalaConsumer {
  private var checks = 0
  private def check(value: Boolean): Unit = {
    checks += 1
    assert(value, s"check $checks")
  }
  def main(args: Array[String]): Unit = {
    val t = new Target(); val r = new Reader(); val h = new Holder(t)
    val independent = new Reader(); val alias = new Holder(t)
    for (style <- 0 until 2) {
      for (x <- Array(Int.MinValue,Int.MaxValue,-7,-1,0,1,3,7,32768,65536)) {
        if (style == 0) { r.setInt(x); r.setOther(3) } else { h.setInt(x); h.setOther(3) }
        val before = t.count()
        check((if (style == 0) r.pair(t) else h.pair()) == x - 3)
        check(t.left() == x); check(t.right() == 3); check(t.count() == before + 1)
        check((if (style == 0) r.immutable(t) else h.immutable()) == 19 - x)
        check(t.left() == 19); check(t.right() == x)
        if (style == 0) r.unit(t) else h.unit()
        check(t.left() == x); check(t.right() == 3)
        check((if (style == 0) r.mixed(t) else h.mixed()) == x)
        check(t.wideFirst() == 4294967297L)
        check((if (style == 0) r.add(3,t) else h.add(3)) == (x + 3) - 3)
        check((if (style == 0) r.subtract(3,t) else h.subtract(3)) == (x - 3) - 3)
        check((if (style == 0) r.multiply(3,t) else h.multiply(3)) == (x * 3) - 3)
        check((if (style == 0) r.divide(3,t) else h.divide(3)) == (x / 3) - 3)
        check((if (style == 0) r.remainder(3,t) else h.remainder(3)) == (x % 3) - 3)
        check((if (style == 0) r.nested(3,t) else h.nested(3)) == (x + 3) - 3)
        if (style == 0) { check(r.shadow(17,t) == 17 - x); check(t.left() == 17); check(t.right() == x) }
        val count = t.count()
        try { if (style == 0) r.divide(0,t) else h.divide(0); assert(false) }
        catch { case _: ArithmeticException => check(t.count() == count) }
        check((if (style == 0) independent.pair(t) else alias.pair()) == 4)
      }
      for (x <- Array(true,false)) {
        if (style == 0) r.setBoolean(x) else h.setBoolean(x)
        check((if (style == 0) r.readBoolean(t) else h.readBoolean()) == x); check(t.flagFirst() == x)
      }
      for (x <- Array(Long.MinValue,Long.MaxValue,4294967297L,-1L,0L,1L)) {
        if (style == 0) r.setLong(x) else h.setLong(x)
        check((if (style == 0) r.readLong(t) else h.readLong()) == x); check(t.wideFirst() == x)
      }
      for (bits <- Array(0,0x80000000,1,0x7f7fffff,0x7f800000,0x7fc12345)) {
        val x = java.lang.Float.intBitsToFloat(bits); if (style == 0) r.setFloat(x) else h.setFloat(x)
        check(java.lang.Float.floatToRawIntBits(if (style == 0) r.readFloat(t) else h.readFloat()) == bits)
        check(java.lang.Float.floatToRawIntBits(t.smallFirst()) == bits)
      }
      for (bits <- Array(0L,0x8000000000000000L,1L,0x7fefffffffffffffL,0x7ff0000000000000L,0x7ff8123456789abcL)) {
        val x = java.lang.Double.longBitsToDouble(bits); if (style == 0) r.setDouble(x) else h.setDouble(x)
        check(java.lang.Double.doubleToRawLongBits(if (style == 0) r.readDouble(t) else h.readDouble()) == bits)
        check(java.lang.Double.doubleToRawLongBits(t.largeFirst()) == bits)
      }
    }
    val empty = new Holder(null)
    try { r.divide(0,null); assert(false) } catch { case _: ArithmeticException => check(true) }
    try { empty.divide(0); assert(false) } catch { case _: ArithmeticException => check(true) }
    try { r.pair(null); assert(false) } catch { case _: NullPointerException => check(true) }
    try { empty.pair(); assert(false) } catch { case _: NullPointerException => check(true) }
    check(new Holder(new Target()).pair() == 4)
    println(s"OK $checks checks")
  }
}
