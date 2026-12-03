import example.*
object ScalaEdgeConsumer {
  private var checks=0
  private def check(value:Boolean):Unit={checks+=1;assert(value,s"check $checks")}
  private def arm(key:Double,flag:Boolean,other:Boolean):Int =
    if(key==0) {if(flag) 2 else if(other) 1 else 0}
    else if(key == -1) 2 else if(key==1.5 || key==2 && flag) 0 else 1
  private def same(a:Float,b:Float):Boolean=if(b.isNaN) a.isNaN else java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  private def same(a:Double,b:Double):Boolean=if(b.isNaN) a.isNaN else java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def main(args:Array[String]):Unit={
    val t=new Target;val r=new Reader;val h=new Holder(t)
    for(key<-Array[Double](0.0,-0.0,Double.NaN,java.lang.Double.longBitsToDouble(0xfff8000000000123L),Double.PositiveInfinity,Double.NegativeInfinity,Double.MinPositiveValue,-Double.MinPositiveValue,Double.MaxValue,-Double.MaxValue,Float.MinPositiveValue,-Float.MinPositiveValue,Float.MaxValue,-Float.MaxValue,1,1.5,2,-1,java.lang.Math.nextUp(1.0),java.lang.Math.nextUp(1.0f));flag<-Array(false,true);other<-Array(false,true)) {
      val f=key.toFloat
      r.setFloatingKey(f);h.setFloatingKey(key);r.setFlag(flag);h.setFlag(flag);r.setOther(other);h.setOther(other)
      val fr=arm(f,flag,other);val dr=arm(key,flag,other)
      val expected=if(fr==0) Int.MinValue else if(fr==2) Int.MaxValue else 13
      val before=t.count();val ri=r.callInt(13,t)
      check(ri==expected);check(t.firstValueInt()==expected);check(t.secondValueInt()==13);check(t.count()==before+1)
      val expectedHeld=if(dr==0) Int.MinValue else if(dr==2) Int.MaxValue else 13
      val beforeHeld=t.count();val hi=h.callInt(0L,-0.0d,13)
      check(hi==13);check(t.firstValueInt()==13);check(t.secondValueInt()==expectedHeld);check(t.count()==beforeHeld+1)
      val fv=java.lang.Float.intBitsToFloat(0x7fc00123);val fe=if(fr==0) -0.0f else if(fr==2) Float.MinPositiveValue else fv
      val beforeFloat=t.count();val rf=r.callFloat(fv,t)
      check(same(rf,fe));check(same(t.firstValueFloat(),fe));check(same(t.secondValueFloat(),fv));check(t.count()==beforeFloat+1)
      val dv=java.lang.Double.longBitsToDouble(0x7ff8000000000123L);val de=if(dr==0) -0.0d else if(dr==2) Double.MinPositiveValue else dv
      val beforeDouble=t.count();val rd=h.callDouble(0L,-0.0d,dv)
      check(same(rd,dv));check(same(t.firstValueDouble(),dv));check(same(t.secondValueDouble(),de));check(t.count()==beforeDouble+1)
      val fi=if(f==1 && flag) -0.0f else f;val beforeFi=t.count();val resultFi=r.identity(f,t)
      check(same(resultFi,fi));check(same(t.firstValueFloat(),fi));check(same(t.secondValueFloat(),f));check(t.count()==beforeFi+1)
      val di=if(key==1 && flag) -0.0d else key;val beforeDi=t.count();val resultDi=h.identity(key,t)
      check(same(resultDi,di));check(same(t.firstValueDouble(),di));check(same(t.secondValueDouble(),key));check(t.count()==beforeDi+1)
      val beforeNull=t.count();try {r.identity(f,null);check(false)} catch {case _:NullPointerException=>check(true)};check(t.count()==beforeNull)
      try {h.identity(key,null);check(false)} catch {case _:NullPointerException=>check(true)};check(t.count()==beforeNull)
    }
    println(s"OK $checks checks")
  }
}
