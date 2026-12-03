import example.*
object ScalaConsumer {
  private var checks=0
  private def check(value:Boolean):Unit={checks+=1;assert(value,s"check $checks")}
  private def arm(key:Int,flag:Boolean,other:Boolean):Int =
    if(key==0) {if(flag) 2 else if(other) 1 else 0}
    else if(key==65536) 0 else if(key==Int.MinValue) 2
    else if(key==Int.MaxValue && flag) 0 else 1
  def main(args:Array[String]):Unit={
    val t=new Target;val r=new Reader;val h=new Holder(t)
    for(key<-Array(Int.MinValue,Int.MaxValue,-65536,-1,0,1,32767,-32769,65536);flag<-Array(false,true);other<-Array(false,true)) {
      r.setKey(key);h.setKey(key);r.setFlag(flag);h.setFlag(flag);r.setOther(other);h.setOther(other)
      val choice=arm(key,flag,other)
      for(x<-Array[Int](Int.MinValue,0,Int.MaxValue)) {
        val expected:Int=if(choice==0) -2147483648 else if(choice==2) 2147483647 else x
        val before=t.count();val result=r.callInt(x,t)
        check(result==expected);check(t.firstValueInt()==expected);check(t.secondValueInt()==x);check(t.count()==before+1)
        val again=t.count();val held=h.callInt(4294967297L,-0.0d,x)
        check(held==x);check(t.firstValueInt()==x);check(t.secondValueInt()==expected);check(t.count()==again+1)
      }
      for(x<-Array[Boolean](false,true)) {
        val expected:Boolean=if(choice==0) false else if(choice==2) true else x
        val before=t.count();val result=r.callBoolean(x,t)
        check(result==expected);check(t.firstValueBoolean()==expected);check(t.secondValueBoolean()==x);check(t.count()==before+1)
        val again=t.count();val held=h.callBoolean(4294967297L,-0.0d,x)
        check(held==x);check(t.firstValueBoolean()==x);check(t.secondValueBoolean()==expected);check(t.count()==again+1)
      }
      for(x<-Array[Long](Long.MinValue,0L,Long.MaxValue)) {
        val expected:Long=if(choice==0) -9223372036854775808L else if(choice==2) 9223372036854775807L else x
        val before=t.count();val result=r.callLong(x,t)
        check(result==expected);check(t.firstValueLong()==expected);check(t.secondValueLong()==x);check(t.count()==before+1)
        val again=t.count();val held=h.callLong(4294967297L,-0.0d,x)
        check(held==x);check(t.firstValueLong()==x);check(t.secondValueLong()==expected);check(t.count()==again+1)
      }
      for(x<-Array[Float](-0.0f,Float.MinPositiveValue,java.lang.Float.intBitsToFloat(0x7fc00001))) {
        val expected:Float=if(choice==0) -0.0f else if(choice==2) 1.4e-45f else x
        val before=t.count();val result=r.callFloat(x,t)
        check(java.lang.Float.floatToRawIntBits(result)==java.lang.Float.floatToRawIntBits(expected));check(java.lang.Float.floatToRawIntBits(t.firstValueFloat())==java.lang.Float.floatToRawIntBits(expected));check(java.lang.Float.floatToRawIntBits(t.secondValueFloat())==java.lang.Float.floatToRawIntBits(x));check(t.count()==before+1)
        val again=t.count();val held=h.callFloat(4294967297L,-0.0d,x)
        check(java.lang.Float.floatToRawIntBits(held)==java.lang.Float.floatToRawIntBits(x));check(java.lang.Float.floatToRawIntBits(t.firstValueFloat())==java.lang.Float.floatToRawIntBits(x));check(java.lang.Float.floatToRawIntBits(t.secondValueFloat())==java.lang.Float.floatToRawIntBits(expected));check(t.count()==again+1)
      }
      for(x<-Array[Double](-0.0d,Double.MinPositiveValue,java.lang.Double.longBitsToDouble(0x7ff8000000000001L))) {
        val expected:Double=if(choice==0) -0.0d else if(choice==2) 4.9e-324 else x
        val before=t.count();val result=r.callDouble(x,t)
        check(java.lang.Double.doubleToRawLongBits(result)==java.lang.Double.doubleToRawLongBits(expected));check(java.lang.Double.doubleToRawLongBits(t.firstValueDouble())==java.lang.Double.doubleToRawLongBits(expected));check(java.lang.Double.doubleToRawLongBits(t.secondValueDouble())==java.lang.Double.doubleToRawLongBits(x));check(t.count()==before+1)
        val again=t.count();val held=h.callDouble(4294967297L,-0.0d,x)
        check(java.lang.Double.doubleToRawLongBits(held)==java.lang.Double.doubleToRawLongBits(x));check(java.lang.Double.doubleToRawLongBits(t.firstValueDouble())==java.lang.Double.doubleToRawLongBits(x));check(java.lang.Double.doubleToRawLongBits(t.secondValueDouble())==java.lang.Double.doubleToRawLongBits(expected));check(t.count()==again+1)
      }
      val before=t.count();r.putInt(-1,t);check(t.count()==before+1);check(t.firstValueInt()==(if(choice==0) Int.MinValue else if(choice==2) Int.MaxValue else -1))
    }
    for(flag<-Array(false,true);x<-Array(0,1,2);missing<-Array(false,true)) {
      r.setFlag(flag);val before=t.count();val arithmetic=x==0 && !flag
      try {
        val result=r.trap(x,if(missing) null else t)
        check(!arithmetic && !missing && result==(if(x==0) 7 else if(x==1) 9 else 11))
      } catch {
        case _:ArithmeticException=>check(arithmetic)
        case _:NullPointerException=>check(!arithmetic && missing)
      }
      check(t.count()==before+(if(arithmetic || missing) 0 else 1))
    }
    println(s"OK $checks checks")
  }
}
