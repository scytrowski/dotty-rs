import example.NumericFields
object ScalaConsumer {
  var checks=0
  def check(ok: Boolean): Unit = {checks+=1;assert(ok,s"check $checks")}
  def eq(a: Float,b: Float): Boolean = java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  def eq(a: Double,b: Double): Boolean = java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def state(p: NumericFields,l: Long,f: Float,d: Double): Unit = {check(p.getL()==l);check(eq(p.getF(),f));check(eq(p.getD(),d))}
  def main(args: Array[String]): Unit = {
    val p=new NumericFields;val other=new NumericFields;state(p,9000000000L,-0.0f,Double.MinPositiveValue)
    check(p.getCopied()==Long.MinValue);check(p.isEnabled());check(p.trace()==0)
    val ls=Array(Long.MinValue,Long.MaxValue,-9000000000L,9000000000L,-1L,0L,7L)
    val fs=Array(0f,-0f,Float.MinPositiveValue,Float.MaxValue,Float.PositiveInfinity,Float.NegativeInfinity,java.lang.Float.intBitsToFloat(0x7fc01234))
    val ds=Array(0d,-0d,Double.MinPositiveValue,Double.MaxValue,Double.PositiveInfinity,Double.NegativeInfinity,java.lang.Double.longBitsToDouble(0x7ff8000000001234L))
    for(n <- ls.indices) {
      val l=ls(n);val f=fs(n);val d=ds(n)
      p.setL(l);p.setF(f);p.setD(d);state(p,l,f,d)
      check(p.explicitL()==l);check(eq(p.explicitF(),f));check(eq(p.explicitD(),d))
      check(p.chooseL(true,37L)==l);check(eq(p.chooseF(true,1.5f),f));check(eq(p.chooseD(true,2.5d),d))
      check(p.chooseL(false,37L)==37L);check(eq(p.chooseF(false,1.5f),1.5f));check(eq(p.chooseD(false,2.5d),2.5d))
      p.chooseSet(false,37L,1.5f,2.5d);state(p,l,f,d)
      p.chooseSet(true,37L,1.5f,2.5d);state(p,37L,1.5f,2.5d);p.setAll(l,f,d)
      check(eq(p.matched(0,2.5d),d));check(eq(p.matched(1,2.5d),2.5d))
      p.matchSet(0,f,1.5f);check(eq(p.getF(),f));p.matchSet(1,f,1.5f);check(eq(p.getF(),1.5f));p.setF(f)
      p.resetTrace();p.loop(0,l,f,d);state(p,l,f,d);check(p.trace()==0)
      p.loop(3,l,f,d);state(p,l,f,d);check(p.trace()==3)
      check(p.shadow()==17L);check(p.getL()==l);check(p.copy()==l);check(p.getCopied()==l)
      check(eq(p.throughCall(),d));check(eq(p.returned(),d));check(p.discarded()==7)
      p.resetTrace();p.ordered(l,f,d);state(p,l,f,d);check(p.trace()==123);check(p.isEnabled())
    }
    state(other,9000000000L,-0.0f,Double.MinPositiveValue)
    p.toggle(false);check(!p.isEnabled());p.toggle(true);check(p.isEnabled())
    p.setAll(3L,1.5f,2.5d);p.resetTrace()
    try{p.exceptional(101L,0,-9d);throw new AssertionError("exception lost")}catch{case _: ArithmeticException => checks+=1}
    state(p,101L,1.5f,2.5d);check(p.trace()==1)
    println(s"OK $checks checks")
  }
}
