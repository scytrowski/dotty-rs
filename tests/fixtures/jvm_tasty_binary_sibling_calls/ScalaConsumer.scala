import example.*

object ScalaConsumer {
  var checks = 0
  val reader = new Reader()
  def check(value: Boolean): Unit = {
    assert(value, "check " + checks)
    checks += 1
  }
  def equal[A](actual: A, expected: A): Unit = {
    // Boxed equality preserves signed zeros and treats all NaNs as equal.
    check(actual.asInstanceOf[AnyRef].equals(expected.asInstanceOf[AnyRef]))
  }
  def npe(call: => Any): Unit = {
    try { call; throw new AssertionError("missing NPE") }
    catch { case _: NullPointerException => checks += 1 }
  }
  def pair[A,B](lefts: Array[A], rights: Array[B], direct: (Target,A,B) => B,
                field: (Holder,A,B) => B, leftValue: Target => A,
                rightValue: Target => B): Unit = {
    for (left <- lefts; right <- rights) {
      val target = new Target(); val other = new Target()
      val holder = new Holder(target); val alias = new Holder(target)
      equal(direct(target,left,right),right)
      equal(leftValue(target),left); equal(rightValue(target),right)
      check(target.observed()==1)
      equal(field(holder,left,right),right)
      equal(leftValue(target),left); equal(rightValue(target),right)
      check(target.observed()==2)
      equal(field(alias,left,right),right)
      equal(leftValue(target),left); equal(rightValue(target),right)
      check(target.observed()==3); check(other.observed()==0)
    }
    npe(direct(null,lefts(0),rights(0)))
    npe(field(new Holder(null),lefts(0),rights(0)))
  }
  def same[A](values: Array[A], middle: (Target,A,A)=>A, last: (Target,A,A)=>A,
              swap: (Target,A,A)=>A, repeat: (Target,A)=>A,
              wide: (Holder,A,A)=>A, parens: (Holder,A,A)=>A,
              fieldRepeat: (Holder,A,A)=>A,
              store: (Target,A,A)=>Unit, fieldStore: (Holder,A,A)=>Unit,
              leftValue: Target=>A, rightValue: Target=>A): Unit = {
    for (left <- values; right <- values) {
      val target = new Target(); val holder = new Holder(target)
      equal(middle(target,left,right),right); check(target.observed()==1)
      equal(last(target,left,right),right); check(target.observed()==2)
      equal(swap(target,left,right),left); check(target.observed()==3)
      equal(leftValue(target),right); equal(rightValue(target),left)
      equal(repeat(target,left),left); check(target.observed()==4)
      equal(leftValue(target),left); equal(rightValue(target),left)
      equal(wide(holder,left,right),right); check(target.observed()==5)
      equal(parens(holder,left,right),right); check(target.observed()==6)
      equal(fieldRepeat(holder,left,right),left); check(target.observed()==7)
      equal(leftValue(target),left); equal(rightValue(target),left)
      store(target,left,right); check(target.observed()==8)
      equal(leftValue(target),left); equal(rightValue(target),right)
      fieldStore(holder,right,left); check(target.observed()==9)
      equal(leftValue(target),right); equal(rightValue(target),left)
    }
    npe(store(null,values(0),values(0)))
    npe(fieldStore(new Holder(null),values(0),values(0)))
  }
  def main(args: Array[String]): Unit = {
    val ints = Array[Int](Int.MinValue,Int.MaxValue,1,-7)
    val bools = Array[Boolean](false,true)
    val longs = Array[Long](Long.MinValue,Long.MaxValue,1L,0x100000001L)
    val floats = Array[Float](0.0f,-0.0f,java.lang.Float.MIN_VALUE,Float.MaxValue,
                             Float.PositiveInfinity,Float.NegativeInfinity,Float.NaN)
    val doubles = Array[Double](0.0d,-0.0d,java.lang.Double.MIN_VALUE,Double.MaxValue,
                               Double.PositiveInfinity,Double.NegativeInfinity,Double.NaN)
    pair(ints,ints, (t,l,r)=>reader.pairII(t,l,r),
         (h,l,r)=>h.pairII(l,r), _.readLeftI(), _.readRightI())
    pair(ints,bools, (t,l,r)=>reader.pairIB(t,l,r),
         (h,l,r)=>h.pairIB(l,r), _.readLeftI(), _.readRightB())
    pair(ints,longs, (t,l,r)=>reader.pairIL(t,l,r),
         (h,l,r)=>h.pairIL(l,r), _.readLeftI(), _.readRightL())
    pair(ints,floats, (t,l,r)=>reader.pairIF(t,l,r),
         (h,l,r)=>h.pairIF(l,r), _.readLeftI(), _.readRightF())
    pair(ints,doubles, (t,l,r)=>reader.pairID(t,l,r),
         (h,l,r)=>h.pairID(l,r), _.readLeftI(), _.readRightD())
    pair(bools,ints, (t,l,r)=>reader.pairBI(t,l,r),
         (h,l,r)=>h.pairBI(l,r), _.readLeftB(), _.readRightI())
    pair(bools,bools, (t,l,r)=>reader.pairBB(t,l,r),
         (h,l,r)=>h.pairBB(l,r), _.readLeftB(), _.readRightB())
    pair(bools,longs, (t,l,r)=>reader.pairBL(t,l,r),
         (h,l,r)=>h.pairBL(l,r), _.readLeftB(), _.readRightL())
    pair(bools,floats, (t,l,r)=>reader.pairBF(t,l,r),
         (h,l,r)=>h.pairBF(l,r), _.readLeftB(), _.readRightF())
    pair(bools,doubles, (t,l,r)=>reader.pairBD(t,l,r),
         (h,l,r)=>h.pairBD(l,r), _.readLeftB(), _.readRightD())
    pair(longs,ints, (t,l,r)=>reader.pairLI(t,l,r),
         (h,l,r)=>h.pairLI(l,r), _.readLeftL(), _.readRightI())
    pair(longs,bools, (t,l,r)=>reader.pairLB(t,l,r),
         (h,l,r)=>h.pairLB(l,r), _.readLeftL(), _.readRightB())
    pair(longs,longs, (t,l,r)=>reader.pairLL(t,l,r),
         (h,l,r)=>h.pairLL(l,r), _.readLeftL(), _.readRightL())
    pair(longs,floats, (t,l,r)=>reader.pairLF(t,l,r),
         (h,l,r)=>h.pairLF(l,r), _.readLeftL(), _.readRightF())
    pair(longs,doubles, (t,l,r)=>reader.pairLD(t,l,r),
         (h,l,r)=>h.pairLD(l,r), _.readLeftL(), _.readRightD())
    pair(floats,ints, (t,l,r)=>reader.pairFI(t,l,r),
         (h,l,r)=>h.pairFI(l,r), _.readLeftF(), _.readRightI())
    pair(floats,bools, (t,l,r)=>reader.pairFB(t,l,r),
         (h,l,r)=>h.pairFB(l,r), _.readLeftF(), _.readRightB())
    pair(floats,longs, (t,l,r)=>reader.pairFL(t,l,r),
         (h,l,r)=>h.pairFL(l,r), _.readLeftF(), _.readRightL())
    pair(floats,floats, (t,l,r)=>reader.pairFF(t,l,r),
         (h,l,r)=>h.pairFF(l,r), _.readLeftF(), _.readRightF())
    pair(floats,doubles, (t,l,r)=>reader.pairFD(t,l,r),
         (h,l,r)=>h.pairFD(l,r), _.readLeftF(), _.readRightD())
    pair(doubles,ints, (t,l,r)=>reader.pairDI(t,l,r),
         (h,l,r)=>h.pairDI(l,r), _.readLeftD(), _.readRightI())
    pair(doubles,bools, (t,l,r)=>reader.pairDB(t,l,r),
         (h,l,r)=>h.pairDB(l,r), _.readLeftD(), _.readRightB())
    pair(doubles,longs, (t,l,r)=>reader.pairDL(t,l,r),
         (h,l,r)=>h.pairDL(l,r), _.readLeftD(), _.readRightL())
    pair(doubles,floats, (t,l,r)=>reader.pairDF(t,l,r),
         (h,l,r)=>h.pairDF(l,r), _.readLeftD(), _.readRightF())
    pair(doubles,doubles, (t,l,r)=>reader.pairDD(t,l,r),
         (h,l,r)=>h.pairDD(l,r), _.readLeftD(), _.readRightD())
    same(ints, (t,l,r)=>reader.middleI(l,t,r), (t,l,r)=>reader.lastI(l,r,t),
         (t,l,r)=>reader.swapI(t,l,r), (t,v)=>reader.repeatI(t,v),
         (h,l,r)=>h.wideI(9000000000L,l,-0.0d,r,42), (h,l,r)=>h.parenthesizedI(l,r),
         (h,l,r)=>h.repeatI(l), (t,l,r)=>reader.storeI(t,l,r),
         (h,l,r)=>h.storeI(l,r), _.readLeftI(), _.readRightI())
    same(bools, (t,l,r)=>reader.middleB(l,t,r), (t,l,r)=>reader.lastB(l,r,t),
         (t,l,r)=>reader.swapB(t,l,r), (t,v)=>reader.repeatB(t,v),
         (h,l,r)=>h.wideB(9000000000L,l,-0.0d,r,42), (h,l,r)=>h.parenthesizedB(l,r),
         (h,l,r)=>h.repeatB(l), (t,l,r)=>reader.storeB(t,l,r),
         (h,l,r)=>h.storeB(l,r), _.readLeftB(), _.readRightB())
    same(longs, (t,l,r)=>reader.middleL(l,t,r), (t,l,r)=>reader.lastL(l,r,t),
         (t,l,r)=>reader.swapL(t,l,r), (t,v)=>reader.repeatL(t,v),
         (h,l,r)=>h.wideL(9000000000L,l,-0.0d,r,42), (h,l,r)=>h.parenthesizedL(l,r),
         (h,l,r)=>h.repeatL(l), (t,l,r)=>reader.storeL(t,l,r),
         (h,l,r)=>h.storeL(l,r), _.readLeftL(), _.readRightL())
    same(floats, (t,l,r)=>reader.middleF(l,t,r), (t,l,r)=>reader.lastF(l,r,t),
         (t,l,r)=>reader.swapF(t,l,r), (t,v)=>reader.repeatF(t,v),
         (h,l,r)=>h.wideF(9000000000L,l,-0.0d,r,42), (h,l,r)=>h.parenthesizedF(l,r),
         (h,l,r)=>h.repeatF(l), (t,l,r)=>reader.storeF(t,l,r),
         (h,l,r)=>h.storeF(l,r), _.readLeftF(), _.readRightF())
    same(doubles, (t,l,r)=>reader.middleD(l,t,r), (t,l,r)=>reader.lastD(l,r,t),
         (t,l,r)=>reader.swapD(t,l,r), (t,v)=>reader.repeatD(t,v),
         (h,l,r)=>h.wideD(9000000000L,l,-0.0d,r,42), (h,l,r)=>h.parenthesizedD(l,r),
         (h,l,r)=>h.repeatD(l), (t,l,r)=>reader.storeD(t,l,r),
         (h,l,r)=>h.storeD(l,r), _.readLeftD(), _.readRightD())
    println("OK " + checks + " checks")
  }
}
