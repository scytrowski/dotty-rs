import example.*

object ScalaConsumer {
  private var checks = 0
  private def check(value: Boolean): Unit = { checks += 1; assert(value, s"check $checks") }
  private def call(m: Int,style: Int,r: Reader,h: Holder,t: Target,a: Boolean): Boolean = m match {
    case 0 => if (style == 0) r.not(a,t) else h.not(a)
    case 1 => if (style == 0) r.doubleNot(a,t) else h.doubleNot(a)
    case 2 => if (style == 0) r.and(a,t) else h.and(a)
    case 3 => if (style == 0) r.or(a,t) else h.or(a)
    case 4 => if (style == 0) r.xor(a,t) else h.xor(a)
    case 5 => if (style == 0) r.notAnd(a,t) else h.notAnd(a)
    case 6 => if (style == 0) r.nested(a,t) else h.nested(a)
    case 7 => if (style == 0) r.andTrue(a,t) else h.andTrue(a)
    case 8 => if (style == 0) r.falseOr(a,t) else h.falseOr(a)
    case 9 => if (style == 0) r.notField(a,t) else h.notField(a)
    case _ => throw new AssertionError()
  }
  def main(args: Array[String]): Unit = {
    val truth = Array(Array(true,false,true,false),Array(false,true,false,true),Array(false,false,false,true),
      Array(false,true,true,true),Array(false,true,true,false),Array(true,true,true,false),Array(true,true,true,true),
      Array(false,true,false,true),Array(false,true,false,true),Array(true,true,false,false))
    val t = new Target(); val r = new Reader(); val h = new Holder(t)
    val independent = new Reader(); val alias = new Holder(t)
    for (style <- 0 until 2; flag <- Array(false,true); a <- Array(false,true); other <- Array(false,true)) {
      if (style == 0) { r.setFlag(flag); r.setOther(other) } else { h.setFlag(flag); h.setOther(other) }
      val column = (if (flag) 2 else 0) + (if (a) 1 else 0)
      for (m <- 0 until 10) {
        val before = t.count(); val expected = truth(m)(column)
        check(call(m,style,r,h,t,a) == (expected != other))
        check(t.left() == expected); check(t.right() == other); check(t.count() == before + 1)
      }
      var before = t.count()
      check((if (style == 0) r.second(a,t) else h.second(a)) == (flag != !a))
      check(t.left() == flag); check(t.right() == !a); check(t.count() == before + 1)
      before = t.count()
      check((if (style == 0) r.wide(a,t) else h.wide(a)) == truth(5)(column))
      check(t.left() == truth(5)(column)); check(t.wideSeen() == 4294967297L); check(t.count() == before + 1)
      before = t.count()
      check((if (style == 0) r.tail(a,t) else h.tail(a)) == !a)
      check(t.left() == !a); check(java.lang.Double.doubleToRawLongBits(t.tailSeen()) == 0x8000000000000000L); check(t.count() == before + 1)
      before = t.count(); if (style == 0) r.unit(a,t) else h.unit(a)
      check(t.left() == !a); check(t.right() == truth(3)(column)); check(t.count() == before + 1)
      before = t.count(); check((if (style == 0) r.resultInt(a,t) else h.resultInt(a)) == 7)
      check(t.left() == !a); check(t.count() == before + 1)
      before = t.count(); check((if (style == 0) r.resultLong(a,t) else h.resultLong(a)) == 4294967297L)
      check(t.left() == !a); check(t.count() == before + 1)
      before = t.count(); check(java.lang.Float.floatToRawIntBits(if (style == 0) r.resultFloat(a,t) else h.resultFloat(a)) == 0x80000000)
      check(t.left() == !a); check(t.count() == before + 1)
      before = t.count(); check(java.lang.Double.doubleToRawLongBits(if (style == 0) r.resultDouble(a,t) else h.resultDouble(a)) == 0x8000000000000000L)
      check(t.left() == !a); check(t.count() == before + 1)
      for (b <- Array(false,true)) {
        before = t.count(); check((if (style == 0) r.both(a,b,t) else h.both(a,b)) == (!a != (b != flag)))
        check(t.left() == !a); check(t.right() == (b != flag)); check(t.count() == before + 1)
        if (style == 0) {
          before = t.count(); check(r.middle(a,t,b) == (!a != (b != flag)))
          check(t.left() == !a); check(t.right() == (b != flag)); check(t.count() == before + 1)
        }
      }
      before = t.count(); check((if (style == 0) r.shadow(a,t) else h.shadow(a)) == (!a != !flag))
      check(t.left() == !a); check(t.right() == !flag); check(t.count() == before + 1)
      before = t.count(); check((if (style == 0) r.fields(t) else h.fields()) == flag)
      check(t.left() == !flag); check(t.right()); check(t.count() == before + 1)
      before = t.count(); check(if (style == 0) independent.fields(t) else alias.fields())
      check(!t.left()); check(t.right()); check(t.count() == before + 1)
    }
    val before = t.count(); val empty = new Holder(null)
    try { r.not(false,null); assert(false) } catch { case _: NullPointerException => check(true) }
    check(t.count() == before)
    try { empty.nested(true); assert(false) } catch { case _: NullPointerException => check(true) }
    check(t.count() == before)
    val separate = new Target(); check(new Holder(separate).fields()); check(separate.count() == 1); check(t.count() == before)
    println(s"OK $checks checks")
  }
}
