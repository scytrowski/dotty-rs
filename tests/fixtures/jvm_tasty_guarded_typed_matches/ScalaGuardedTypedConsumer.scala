import example.*
object ScalaGuardedTypedConsumer {
  private var checks=0
  private def check(value:Boolean):Unit={checks+=1;assert(value,s"check $checks")}
  private def same(a:Float,b:Float):Boolean=if(b.isNaN) a.isNaN else java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  private def same(a:Double,b:Double):Boolean=if(b.isNaN) a.isNaN else java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def main(args:Array[String]):Unit={
    val t=new Target;val r=new Reader
    for(flag<-Array(false,true);other<-Array(false,true);guard<-Array(false,true);missing<-Array(false,true)){
      r.setFlag(flag);r.setOther(other);r.setGuard(guard);val receiver=if(missing) null else t
      val h=new Holder(receiver);h.setKey(0);h.setFlag(flag);h.setOther(other);h.setGuard(guard)
      val arithmetic = !flag && !other && guard;val success = !arithmetic && !missing
      for(x<-Array[Int](Int.MinValue,-1,0,1,Int.MaxValue)){
        val before=t.count();val a=t.firstValueInt();val b=t.secondValueInt();val expected:Int=if(flag) Int.MaxValue else if(other) Int.MinValue else x
        try{check(r.chooseInt(x,receiver)==expected && success)}
        catch{case _:ArithmeticException=>check(arithmetic);case _:NullPointerException=>check(!arithmetic && missing)}
        check(t.count()==before+(if(success) 1 else 0));check(t.firstValueInt()==(if(success) expected else a));check(t.secondValueInt()==(if(success) x else b))
        val heldBefore=t.count();val heldA=t.firstValueInt();val heldB=t.secondValueInt();val heldExpected=if(guard) x else if(flag) Int.MaxValue else if(other) x else Int.MinValue
        try{check(h.callInt(4294967297L,-0.0d,x)==x && !missing)}catch{case _:NullPointerException=>check(missing)}
        check(t.count()==heldBefore+(if(missing) 0 else 1));check(t.firstValueInt()==(if(missing) heldA else x));check(t.secondValueInt()==(if(missing) heldB else heldExpected))
      }
      for(x<-Array(false,true)){
        val before=t.count();val a=t.firstValueBoolean();val b=t.secondValueBoolean();val expected:Boolean=if(flag) true else if(other) false else x
        try{check(r.chooseBoolean(x,receiver)==expected && success)}
        catch{case _:ArithmeticException=>check(arithmetic);case _:NullPointerException=>check(!arithmetic && missing)}
        check(t.count()==before+(if(success) 1 else 0));check(t.firstValueBoolean()==(if(success) expected else a));check(t.secondValueBoolean()==(if(success) x else b))
      }
      for(x<-Array[Long](Long.MinValue,-1,0,1,Long.MaxValue)){
        val before=t.count();val a=t.firstValueLong();val b=t.secondValueLong();val expected:Long=if(flag) Long.MaxValue else if(other) Long.MinValue else x
        try{check(r.chooseLong(x,receiver)==expected && success)}
        catch{case _:ArithmeticException=>check(arithmetic);case _:NullPointerException=>check(!arithmetic && missing)}
        check(t.count()==before+(if(success) 1 else 0));check(t.firstValueLong()==(if(success) expected else a));check(t.secondValueLong()==(if(success) x else b))
      }
      for(x<-Array[Float](Float.NegativeInfinity,-Float.MaxValue,-Float.MinPositiveValue,-0.0f,0.0f,Float.MinPositiveValue,Float.MaxValue,Float.PositiveInfinity,java.lang.Float.intBitsToFloat(0x7fc00123))){
        val before=t.count();val a=t.firstValueFloat();val b=t.secondValueFloat();val expected:Float=if(flag) Float.MinPositiveValue else if(other) -0.0f else x
        try{check(same(r.chooseFloat(x,receiver),expected) && success)}
        catch{case _:ArithmeticException=>check(arithmetic);case _:NullPointerException=>check(!arithmetic && missing)}
        check(t.count()==before+(if(success) 1 else 0));check(same(t.firstValueFloat(),(if(success) expected else a)));check(same(t.secondValueFloat(),(if(success) x else b)))
      }
      for(x<-Array[Double](Double.NegativeInfinity,-Double.MaxValue,-Double.MinPositiveValue,-0.0d,0.0d,Double.MinPositiveValue,Double.MaxValue,Double.PositiveInfinity,java.lang.Double.longBitsToDouble(0x7ff8000000000123L))){
        val before=t.count();val a=t.firstValueDouble();val b=t.secondValueDouble();val expected:Double=if(flag) Double.MinPositiveValue else if(other) -0.0d else x
        try{check(same(r.chooseDouble(x,receiver),expected) && success)}
        catch{case _:ArithmeticException=>check(arithmetic);case _:NullPointerException=>check(!arithmetic && missing)}
        check(t.count()==before+(if(success) 1 else 0));check(same(t.firstValueDouble(),(if(success) expected else a)));check(same(t.secondValueDouble(),(if(success) x else b)))
      }
      for(x<-Array(false,true)){
        val before=t.count();val a=t.firstValueInt();val b=t.secondValueInt();val expected=if(x && flag) 7 else if(other) 9 else if(x) 11 else 13
        try{check(r.mixed(x,receiver)==expected && !missing)}catch{case _:NullPointerException=>check(missing)}
        check(t.count()==before+(if(missing) 0 else 1));check(t.firstValueInt()==(if(missing) a else expected));check(t.secondValueInt()==(if(missing) b else 0))
      }
    }
    println(s"OK $checks checks")
  }
}
