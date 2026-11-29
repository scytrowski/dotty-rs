import example.UnitCalls
object ScalaConsumer {
  var checks: Int = 0
  def check(ok: Boolean): Unit = {checks += 1; assert(ok,s"check $checks")}
  class Recording extends UnitCalls {
    var calls = 0; var ri = 0; var rl = 0L; var rb = false; var rf = 0f; var rd = 0d
    override def sink(i: Int,l: Long,b: Boolean,f: Float,d: Double): Unit = {
      calls += 1; ri=i; rl=l; rb=b; rf=f; rd=d; super.sink(i,l,b,f,d)
    }
    def recorded(i: Int,l: Long,b: Boolean,f: Float,d: Double): Boolean =
      ri==i && rl==l && rb==b && java.lang.Float.floatToRawIntBits(rf)==java.lang.Float.floatToRawIntBits(f) &&
        java.lang.Double.doubleToRawLongBits(rd)==java.lang.Double.doubleToRawLongBits(d)
  }
  def main(args: Array[String]): Unit = {
    val p=new Recording
    val ls=Array(Long.MinValue,Long.MaxValue,-9000000000L,9000000000L,-1L,0L,7L)
    val fs=Array(0f,-0f,Float.MinPositiveValue,Float.MaxValue,Float.PositiveInfinity,Float.NegativeInfinity,java.lang.Float.intBitsToFloat(0x7fc01234))
    val ds=Array(0d,-0d,Double.MinPositiveValue,Double.MaxValue,Double.PositiveInfinity,Double.NegativeInfinity,java.lang.Double.longBitsToDouble(0x7ff8000000001234L))
    for(n <- ls.indices) {
      val i=n-3;val l=ls(n);val b=n%2==0;val f=fs(n);val d=ds(n);val before=p.calls
      p.reset();p.forward(i,l,b,f,d);check(p.read()==6);check(p.calls==before+1);check(p.recorded(i,l,b,f,d))
      p.reset();p.ordered(i,l,b,f,d);check(p.read()==123456);check(p.calls==before+2);check(p.recorded(i,l,b,f,d))
    }
    p.reset();p.noarg();check(p.read()==7)
    p.reset();p.sequence();check(p.read()==77)
    p.reset();p.tail();check(p.read()==7)
    p.reset();check(p.statement()==42);check(p.read()==7)
    for(b <- Array(false,true)) {
      p.reset();p.choose(b);check(p.read()==7)
      p.reset();p.maybe(b);check(p.read()==(if b then 7 else 0))
      p.reset();p.early(b);check(p.read()==(if b then 0 else 7))
      p.reset();p.emptyIf(b);check(p.read()==0);p.emptyMaybe(b);check(p.read()==0)
    }
    for(i <- Array(0,1)){p.reset();p.cases(i);check(p.read()==7)}
    for(n <- Array(0,1,3)) {
      val expected=if n==0 then 0 else if n==1 then 7 else 777
      p.reset();p.loop(n);check(p.read()==expected);p.reset();p.recur(n);check(p.read()==expected)
    }
    p.reset();p.returned();check(p.read()==7);p.reset();p.ascribed();check(p.read()==7)
    val before=p.calls;p.reset()
    try {p.exceptional(0);throw new AssertionError("exception lost")} catch {case _: ArithmeticException => checks+=1}
    check(p.read()==1234);check(p.calls==before)
    println(s"OK $checks checks")
  }
}
