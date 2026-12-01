import example.*

object ScalaConsumer {
  var checks = 0
  val reader = new Reader()
  def check(value: Boolean): Unit = { assert(value,"check " + checks); checks += 1 }
  // Boxed equality preserves signed zeros and treats all NaNs as equal.
  def equal[A](actual: A, expected: A): Unit =
    check(actual.asInstanceOf[AnyRef].equals(expected.asInstanceOf[AnyRef]))
  def npe(call: => Any): Unit = {
    try { call; throw new AssertionError("missing NPE") }
    catch { case _: NullPointerException => checks += 1 }
  }
  def literal[A](value: A, ref: Target=>A, field: Holder=>A, stored: Target=>A): Unit = {
    val target = new Target(); val other = new Target()
    val holder = new Holder(target); val alias = new Holder(target)
    equal(ref(target),value); equal(stored(target),value); check(target.observed()==1)
    equal(field(holder),value); equal(stored(target),value); check(target.observed()==2)
    equal(field(alias),value); equal(stored(target),value); check(target.observed()==3)
    check(other.observed()==0)
    npe(ref(null)); npe(field(new Holder(null)))
  }
  def mixed[A,B](literalLeft: A, literalRight: B, lefts: Array[A], rights: Array[B],
                  ref: (A,Target)=>B, field: (Holder,B)=>B,
                  leftValue: Target=>A, rightValue: Target=>B): Unit = {
    for (left <- lefts; right <- rights) {
      val target = new Target(); val other = new Target()
      val holder = new Holder(target); val alias = new Holder(target)
      equal(ref(left,target),literalRight)
      equal(leftValue(target),left); equal(rightValue(target),literalRight)
      check(target.observed()==1)
      equal(field(holder,right),right)
      equal(leftValue(target),literalLeft); equal(rightValue(target),right)
      check(target.observed()==2)
      equal(field(alias,right),right)
      equal(leftValue(target),literalLeft); equal(rightValue(target),right)
      check(target.observed()==3); check(other.observed()==0)
    }
    npe(ref(lefts(0),null)); npe(field(new Holder(null),rights(0)))
  }
  def both[A](left: A, right: A, ref: Target=>A, field: Holder=>A,
              store: Target=>Unit, fieldStore: Holder=>Unit,
              leftValue: Target=>A, rightValue: Target=>A): Unit = {
    val target = new Target(); val holder = new Holder(target)
    equal(ref(target),left); equal(leftValue(target),right)
    equal(rightValue(target),left); check(target.observed()==1)
    equal(field(holder),right); equal(leftValue(target),left)
    equal(rightValue(target),right); check(target.observed()==2)
    store(target); equal(leftValue(target),left)
    equal(rightValue(target),right); check(target.observed()==3)
    fieldStore(holder); equal(leftValue(target),right)
    equal(rightValue(target),left); check(target.observed()==4)
    npe(ref(null)); npe(field(new Holder(null)))
    npe(store(null)); npe(fieldStore(new Holder(null)))
  }
  def main(args: Array[String]): Unit = {
    val ints = Array[Int](Int.MinValue,Int.MaxValue,1,-7)
    val bools = Array[Boolean](false,true)
    val longs = Array[Long](Long.MinValue,Long.MaxValue,1L,0x100000001L)
    val floats = Array[Float](0.0f,-0.0f,java.lang.Float.MIN_VALUE,Float.MaxValue,
                             Float.PositiveInfinity,Float.NegativeInfinity,Float.NaN)
    val doubles = Array[Double](0.0d,-0.0d,java.lang.Double.MIN_VALUE,Double.MaxValue,
                               Double.PositiveInfinity,Double.NegativeInfinity,Double.NaN)
    literal(0, t=>reader.lit0(t), _.lit0(), _.readRightI())
    literal(5, t=>reader.lit1(t), _.lit1(), _.readRightI())
    literal(6, t=>reader.lit2(t), _.lit2(), _.readRightI())
    literal(127, t=>reader.lit3(t), _.lit3(), _.readRightI())
    literal(128, t=>reader.lit4(t), _.lit4(), _.readRightI())
    literal(32767, t=>reader.lit5(t), _.lit5(), _.readRightI())
    literal(32768, t=>reader.lit6(t), _.lit6(), _.readRightI())
    literal(-2147483648, t=>reader.lit7(t), _.lit7(), _.readRightI())
    literal(2147483647, t=>reader.lit8(t), _.lit8(), _.readRightI())
    literal(0xffffffff, t=>reader.lit9(t), _.lit9(), _.readRightI())
    literal(1_000, t=>reader.lit10(t), _.lit10(), _.readRightI())
    literal(false, t=>reader.lit11(t), _.lit11(), _.readRightB())
    literal(true, t=>reader.lit12(t), _.lit12(), _.readRightB())
    literal(0L, t=>reader.lit13(t), _.lit13(), _.readRightL())
    literal(1L, t=>reader.lit14(t), _.lit14(), _.readRightL())
    literal(-9223372036854775808L, t=>reader.lit15(t), _.lit15(), _.readRightL())
    literal(9223372036854775807L, t=>reader.lit16(t), _.lit16(), _.readRightL())
    literal(4294967297L, t=>reader.lit17(t), _.lit17(), _.readRightL())
    literal(0.0f, t=>reader.lit18(t), _.lit18(), _.readRightF())
    literal(-0.0f, t=>reader.lit19(t), _.lit19(), _.readRightF())
    literal(1.0f, t=>reader.lit20(t), _.lit20(), _.readRightF())
    literal(2.0f, t=>reader.lit21(t), _.lit21(), _.readRightF())
    literal(1.4e-45f, t=>reader.lit22(t), _.lit22(), _.readRightF())
    literal(3.4028235e38f, t=>reader.lit23(t), _.lit23(), _.readRightF())
    literal(0.0d, t=>reader.lit24(t), _.lit24(), _.readRightD())
    literal(-0.0d, t=>reader.lit25(t), _.lit25(), _.readRightD())
    literal(1.0d, t=>reader.lit26(t), _.lit26(), _.readRightD())
    literal(4.9e-324, t=>reader.lit27(t), _.lit27(), _.readRightD())
    literal(1.7976931348623157e308d, t=>reader.lit28(t), _.lit28(), _.readRightD())
    mixed(32768,32768,ints,ints, (l,t)=>reader.pairII(l,t),
          (h,r)=>h.pairII(r), _.readLeftI(), _.readRightI())
    mixed(32768,true,ints,bools, (l,t)=>reader.pairIB(l,t),
          (h,r)=>h.pairIB(r), _.readLeftI(), _.readRightB())
    mixed(32768,4294967297L,ints,longs, (l,t)=>reader.pairIL(l,t),
          (h,r)=>h.pairIL(r), _.readLeftI(), _.readRightL())
    mixed(32768,-0.0f,ints,floats, (l,t)=>reader.pairIF(l,t),
          (h,r)=>h.pairIF(r), _.readLeftI(), _.readRightF())
    mixed(32768,4.9e-324,ints,doubles, (l,t)=>reader.pairID(l,t),
          (h,r)=>h.pairID(r), _.readLeftI(), _.readRightD())
    mixed(true,32768,bools,ints, (l,t)=>reader.pairBI(l,t),
          (h,r)=>h.pairBI(r), _.readLeftB(), _.readRightI())
    mixed(true,true,bools,bools, (l,t)=>reader.pairBB(l,t),
          (h,r)=>h.pairBB(r), _.readLeftB(), _.readRightB())
    mixed(true,4294967297L,bools,longs, (l,t)=>reader.pairBL(l,t),
          (h,r)=>h.pairBL(r), _.readLeftB(), _.readRightL())
    mixed(true,-0.0f,bools,floats, (l,t)=>reader.pairBF(l,t),
          (h,r)=>h.pairBF(r), _.readLeftB(), _.readRightF())
    mixed(true,4.9e-324,bools,doubles, (l,t)=>reader.pairBD(l,t),
          (h,r)=>h.pairBD(r), _.readLeftB(), _.readRightD())
    mixed(4294967297L,32768,longs,ints, (l,t)=>reader.pairLI(l,t),
          (h,r)=>h.pairLI(r), _.readLeftL(), _.readRightI())
    mixed(4294967297L,true,longs,bools, (l,t)=>reader.pairLB(l,t),
          (h,r)=>h.pairLB(r), _.readLeftL(), _.readRightB())
    mixed(4294967297L,4294967297L,longs,longs, (l,t)=>reader.pairLL(l,t),
          (h,r)=>h.pairLL(r), _.readLeftL(), _.readRightL())
    mixed(4294967297L,-0.0f,longs,floats, (l,t)=>reader.pairLF(l,t),
          (h,r)=>h.pairLF(r), _.readLeftL(), _.readRightF())
    mixed(4294967297L,4.9e-324,longs,doubles, (l,t)=>reader.pairLD(l,t),
          (h,r)=>h.pairLD(r), _.readLeftL(), _.readRightD())
    mixed(-0.0f,32768,floats,ints, (l,t)=>reader.pairFI(l,t),
          (h,r)=>h.pairFI(r), _.readLeftF(), _.readRightI())
    mixed(-0.0f,true,floats,bools, (l,t)=>reader.pairFB(l,t),
          (h,r)=>h.pairFB(r), _.readLeftF(), _.readRightB())
    mixed(-0.0f,4294967297L,floats,longs, (l,t)=>reader.pairFL(l,t),
          (h,r)=>h.pairFL(r), _.readLeftF(), _.readRightL())
    mixed(-0.0f,-0.0f,floats,floats, (l,t)=>reader.pairFF(l,t),
          (h,r)=>h.pairFF(r), _.readLeftF(), _.readRightF())
    mixed(-0.0f,4.9e-324,floats,doubles, (l,t)=>reader.pairFD(l,t),
          (h,r)=>h.pairFD(r), _.readLeftF(), _.readRightD())
    mixed(4.9e-324,32768,doubles,ints, (l,t)=>reader.pairDI(l,t),
          (h,r)=>h.pairDI(r), _.readLeftD(), _.readRightI())
    mixed(4.9e-324,true,doubles,bools, (l,t)=>reader.pairDB(l,t),
          (h,r)=>h.pairDB(r), _.readLeftD(), _.readRightB())
    mixed(4.9e-324,4294967297L,doubles,longs, (l,t)=>reader.pairDL(l,t),
          (h,r)=>h.pairDL(r), _.readLeftD(), _.readRightL())
    mixed(4.9e-324,-0.0f,doubles,floats, (l,t)=>reader.pairDF(l,t),
          (h,r)=>h.pairDF(r), _.readLeftD(), _.readRightF())
    mixed(4.9e-324,4.9e-324,doubles,doubles, (l,t)=>reader.pairDD(l,t),
          (h,r)=>h.pairDD(r), _.readLeftD(), _.readRightD())
    both(-2147483648,32768, t=>reader.bothI(t), _.bothI(),
         t=>reader.storeI(t), _.storeI(), _.readLeftI(), _.readRightI())
    both(false,true, t=>reader.bothB(t), _.bothB(),
         t=>reader.storeB(t), _.storeB(), _.readLeftB(), _.readRightB())
    both(-9223372036854775808L,4294967297L, t=>reader.bothL(t), _.bothL(),
         t=>reader.storeL(t), _.storeL(), _.readLeftL(), _.readRightL())
    both(-0.0f,1.4e-45f, t=>reader.bothF(t), _.bothF(),
         t=>reader.storeF(t), _.storeF(), _.readLeftF(), _.readRightF())
    both(-0.0d,4.9e-324, t=>reader.bothD(t), _.bothD(),
         t=>reader.storeD(t), _.storeD(), _.readLeftD(), _.readRightD())
    println("OK " + checks + " checks")
  }
}
