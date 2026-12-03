import example.*
object ScalaTypedFallbackConsumer {
  private var checks=0
  private def check(value:Boolean):Unit={checks+=1;assert(value,s"check $checks")}
  private def same(a:Float,b:Float):Boolean=if(b.isNaN) a.isNaN else java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  private def same(a:Double,b:Double):Boolean=if(b.isNaN) a.isNaN else java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def main(args:Array[String]):Unit={
    val t=new Target;val r=new Reader
    for(x<-Array[Int](Int.MinValue,-1,0,1,Int.MaxValue)){val before=t.count();check(r.soleInt(x,t)==x);check(t.firstValueInt()==x);check(t.secondValueInt()==x);check(t.count()==before+1)}
    for(x<-Array(false,true)){val before=t.count();check(r.soleBoolean(x,t)==x);check(t.firstValueBoolean()==x);check(t.secondValueBoolean()==x);check(t.count()==before+1)}
    for(x<-Array[Long](Long.MinValue,-1,0,1,Long.MaxValue)){val before=t.count();check(r.soleLong(x,t)==x);check(t.firstValueLong()==x);check(t.secondValueLong()==x);check(t.count()==before+1)}
    for(x<-Array[Float](Float.NegativeInfinity,-Float.MaxValue,-Float.MinPositiveValue,-0.0f,0.0f,Float.MinPositiveValue,Float.MaxValue,Float.PositiveInfinity,java.lang.Float.intBitsToFloat(0x7fc00123))){val before=t.count();check(same(r.soleFloat(x,t),x));check(same(t.firstValueFloat(),x));check(same(t.secondValueFloat(),x));check(t.count()==before+1)}
    for(x<-Array[Double](Double.NegativeInfinity,-Double.MaxValue,-Double.MinPositiveValue,-0.0d,0.0d,Double.MinPositiveValue,Double.MaxValue,Double.PositiveInfinity,java.lang.Double.longBitsToDouble(0x7ff8000000000123L))){val before=t.count();check(same(r.soleDouble(x,t),x));check(same(t.firstValueDouble(),x));check(same(t.secondValueDouble(),x));check(t.count()==before+1)}
    for(x<-Array(0,-1,1,Int.MinValue,Int.MaxValue);missing<-Array(false,true)){
      val before=t.count();try {check(r.selectorTrap(x,if(missing) null else t)==7 && x!=0 && !missing)}
      catch {case _:ArithmeticException=>check(x==0);case _:NullPointerException=>check(x!=0 && missing)}
      check(t.count()==before+(if(x==0 || missing) 0 else 1))
    }
    println(s"OK $checks checks")
  }
}
