import example.*

object ScalaConsumer {
  var checks = 0
  def check(value: Boolean): Unit = { assert(value,"check " + checks); checks += 1 }
  def throwsType(expected: Class[?], action: => Any): Unit = {
    try { action; throw new AssertionError("missing " + expected) }
    catch { case actual: Throwable => check(expected.isInstance(actual)) }
  }
  def exercise(x: Int, field: Boolean): Unit = {
    val t = new Target(); val other = new Target()
    val h = new Holder(t); val r = new Reader()
    val actual: Array[Int=>Int] = if (field)
      Array(h.add,h.sub,h.mul,h.div,h.rem)
    else Array(v=>r.add(v,t),v=>r.sub(v,t),v=>r.mul(v,t),v=>r.div(v,t),v=>r.rem(v,t))
    val expected = Array(x+3,x-3,x*3,x/3,x%3)
    var calls = 0
    def called(): Unit = { calls += 1; check(t.observed()==calls) }
    for (i <- actual.indices) {
      check(actual(i)(x)==expected(i)); check(t.left()==expected(i)); called()
    }
    check((if(field) h.nested(x) else r.nested(x,t))==x/3)
    check(t.left()==(x+3)*(x-2)); check(t.right()==x/3); called()
    check((if(field) h.both(x) else r.both(x,t))==x%3)
    check(t.left()==x/3); check(t.right()==x%3); called()
    check((if(field) h.ordered(x,7) else r.ordered(x,7,t))==7-x)
    check(t.left()==x-7); check(t.right()==7-x); called()
    check((if(field) h.divideMinusOne(x) else r.divideMinusOne(x,t))==x / -1)
    check(t.left()==x / -1); called()
    check((if(field) h.remainderMinusOne(x) else r.remainderMinusOne(x,t))==0)
    check(t.left()==0); called()
    check((if(field) h.mixedLong(x) else r.mixedLong(x,t))==Long.MinValue)
    check(t.longValue()==Long.MinValue); check(t.right()==(x+3)*(x-2)); called()
    check(java.lang.Double.doubleToRawLongBits(if(field) h.mixedDouble(x) else r.mixedDouble(x,t))==Long.MinValue)
    check(t.left()==(x+3)*(x-2)); check(java.lang.Double.doubleToRawLongBits(t.doubleValue())==Long.MinValue); called()
    check(if(field) h.resultZ(x) else r.resultZ(x,t)); check(t.left()==x+1); called()
    check((if(field) h.resultL(x) else r.resultL(x,t))==4294967297L); check(t.left()==x+1); called()
    check(java.lang.Float.floatToRawIntBits(if(field) h.resultF(x) else r.resultF(x,t))==Int.MinValue); check(t.left()==x+1); called()
    check(java.lang.Double.doubleToRawLongBits(if(field) h.resultD(x) else r.resultD(x,t))==1L); check(t.left()==x+1); called()
    if(field) h.resultV(x) else r.resultV(x,t)
    check(t.left()==x+1); called()
    if(field) { check(h.wideSlots(Long.MaxValue,-0.0d,x)==x+3); check(t.left()==x+3); called() }
    throwsType(classOf[ArithmeticException],if(field) h.divideZero(x) else r.divideZero(x,t))
    throwsType(classOf[ArithmeticException],if(field) h.remainderZero(x) else r.remainderZero(x,t))
    check(t.observed()==calls); check(other.observed()==0)
    val alias = new Holder(t); check(alias.sub(x)==x-3); called()
    val nil = new Holder(null)
    throwsType(classOf[NullPointerException],if(field) nil.add(x) else r.add(x,null))
    // Argument arithmetic precedes the null check at invocation.
    throwsType(classOf[ArithmeticException],if(field) nil.divideZero(x) else r.divideZero(x,null))
    throwsType(classOf[ArithmeticException],if(field) nil.remainderZero(x) else r.remainderZero(x,null))
    check(t.observed()==calls)
  }
  def main(args: Array[String]): Unit = {
    val values=Array(Int.MinValue,Int.MinValue+1,-32769,-128,-7,-3,-1,0,1,2,3,7,127,32768,Int.MaxValue-1,Int.MaxValue)
    for(x <- values) {exercise(x,false);exercise(x,true)}
    println("OK " + checks + " checks")
  }
}
