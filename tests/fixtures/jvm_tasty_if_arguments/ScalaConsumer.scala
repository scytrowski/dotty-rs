import example.*
object ScalaConsumer {
  private var checks=0
  private def check(v: Boolean): Unit={checks+=1;assert(v,s"check $checks")}
  private def call(k: Int,m: Int,s: Int,r: Reader,h: Holder,t: Target,x: Any,y: Any): Any=k match {
    case 0=>val v=x.asInstanceOf[Int];val w=y.asInstanceOf[Int];m match {
      case 0=>if(s==0)r.chooseInt(v,t)else h.chooseInt(v)
      case 1=>if(s==0)r.secondInt(v,t)else h.secondInt(v)
      case 2=>if(s==0)r.bothInt(v,w,t)else h.bothInt(v,w)
      case 3=>if(s==0)r.nestedInt(v,t)else h.nestedInt(v)
      case 4=>if(s==0)r.literalInt(v,t)else h.literalInt(v)
      case 5=>if(s==0)r.wideInt(v,t)else h.wideInt(v)
      case 6=>if(s==0)r.tailInt(v,t)else h.tailInt(v)
      case 7=>if(s==0)r.unitInt(v,t)else h.unitInt(v);null
      case 8=>if(s==0)r.arithmeticInt(v,t)else h.arithmeticInt(v)
      case 9=>if(s==0)r.shadowInt(v,t)else h.shadowInt(v)
      case 10=>r.middleInt(v,t,w)
      case _=>throw new AssertionError()
    }
    case 1=>val v=x.asInstanceOf[Boolean];val w=y.asInstanceOf[Boolean];m match {
      case 0=>if(s==0)r.chooseBoolean(v,t)else h.chooseBoolean(v)
      case 1=>if(s==0)r.secondBoolean(v,t)else h.secondBoolean(v)
      case 2=>if(s==0)r.bothBoolean(v,w,t)else h.bothBoolean(v,w)
      case 3=>if(s==0)r.nestedBoolean(v,t)else h.nestedBoolean(v)
      case 4=>if(s==0)r.literalBoolean(v,t)else h.literalBoolean(v)
      case 5=>if(s==0)r.wideBoolean(v,t)else h.wideBoolean(v)
      case 6=>if(s==0)r.tailBoolean(v,t)else h.tailBoolean(v)
      case 7=>if(s==0)r.unitBoolean(v,t)else h.unitBoolean(v);null
      case 8=>if(s==0)r.logicBoolean(v,t)else h.logicBoolean(v)
      case _=>throw new AssertionError()
    }
    case 2=>val v=x.asInstanceOf[Long];val w=y.asInstanceOf[Long];m match {
      case 0=>if(s==0)r.chooseLong(v,t)else h.chooseLong(v)
      case 1=>if(s==0)r.secondLong(v,t)else h.secondLong(v)
      case 2=>if(s==0)r.bothLong(v,w,t)else h.bothLong(v,w)
      case 3=>if(s==0)r.nestedLong(v,t)else h.nestedLong(v)
      case 4=>if(s==0)r.literalLong(v,t)else h.literalLong(v)
      case 5=>if(s==0)r.wideLong(v,t)else h.wideLong(v)
      case 6=>if(s==0)r.tailLong(v,t)else h.tailLong(v)
      case 7=>if(s==0)r.unitLong(v,t)else h.unitLong(v);null
      case _=>throw new AssertionError()
    }
    case 3=>val v=x.asInstanceOf[Float];val w=y.asInstanceOf[Float];m match {
      case 0=>if(s==0)r.chooseFloat(v,t)else h.chooseFloat(v)
      case 1=>if(s==0)r.secondFloat(v,t)else h.secondFloat(v)
      case 2=>if(s==0)r.bothFloat(v,w,t)else h.bothFloat(v,w)
      case 3=>if(s==0)r.nestedFloat(v,t)else h.nestedFloat(v)
      case 4=>if(s==0)r.literalFloat(v,t)else h.literalFloat(v)
      case 5=>if(s==0)r.wideFloat(v,t)else h.wideFloat(v)
      case 6=>if(s==0)r.tailFloat(v,t)else h.tailFloat(v)
      case 7=>if(s==0)r.unitFloat(v,t)else h.unitFloat(v);null
      case _=>throw new AssertionError()
    }
    case 4=>val v=x.asInstanceOf[Double];val w=y.asInstanceOf[Double];m match {
      case 0=>if(s==0)r.chooseDouble(v,t)else h.chooseDouble(v)
      case 1=>if(s==0)r.secondDouble(v,t)else h.secondDouble(v)
      case 2=>if(s==0)r.bothDouble(v,w,t)else h.bothDouble(v,w)
      case 3=>if(s==0)r.nestedDouble(v,t)else h.nestedDouble(v)
      case 4=>if(s==0)r.literalDouble(v,t)else h.literalDouble(v)
      case 5=>if(s==0)r.wideDouble(v,t)else h.wideDouble(v)
      case 6=>if(s==0)r.tailDouble(v,t)else h.tailDouble(v)
      case 7=>if(s==0)r.unitDouble(v,t)else h.unitDouble(v);null
      case 9=>h.wideLocalsDouble(4294967297L,-0.0d,v)
      case _=>throw new AssertionError()
    }
    case _=>throw new AssertionError()
  }
  private def first(k: Int,t: Target): Any=k match {
    case 0=>t.firstInt()
    case 1=>t.firstBoolean()
    case 2=>t.firstLong()
    case 3=>t.firstFloat()
    case 4=>t.firstDouble()
    case _=>throw new AssertionError()
  }
  private def second(k: Int,t: Target): Any=k match {
    case 0=>t.secondInt()
    case 1=>t.secondBoolean()
    case 2=>t.secondLong()
    case 3=>t.secondFloat()
    case 4=>t.secondDouble()
    case _=>throw new AssertionError()
  }
  private def seed(k: Int,s: Int,r: Reader,h: Holder,v: Any): Unit=k match {
    case 0=>if(s==0)r.setInt(v.asInstanceOf[Int])else h.setInt(v.asInstanceOf[Int])
    case 1=>if(s==0)r.setBoolean(v.asInstanceOf[Boolean])else h.setBoolean(v.asInstanceOf[Boolean])
    case 2=>if(s==0)r.setLong(v.asInstanceOf[Long])else h.setLong(v.asInstanceOf[Long])
    case 3=>if(s==0)r.setFloat(v.asInstanceOf[Float])else h.setFloat(v.asInstanceOf[Float])
    case 4=>if(s==0)r.setDouble(v.asInstanceOf[Double])else h.setDouble(v.asInstanceOf[Double])
    case _=>throw new AssertionError()
  }
  private def trap(m: Int,s: Int,r: Reader,h: Holder,t: Target,x: Int): Int=m match {
    case 0=>if(s==0)r.exception0(x,t)else h.exception0(x)
    case 1=>if(s==0)r.exception1(x,t)else h.exception1(x)
    case 2=>if(s==0)r.exception2(x,t)else h.exception2(x)
    case 3=>if(s==0)r.exception3(x,t)else h.exception3(x)
    case 4=>if(s==0)r.exception4(x,t)else h.exception4(x)
    case 5=>if(s==0)r.exception5(x,t)else h.exception5(x)
    case 6=>if(s==0)r.exception6(x,t)else h.exception6(x)
    case 7=>if(s==0)r.exception7(x,t)else h.exception7(x)
    case _=>throw new AssertionError()
  }
  private def values(k: Int): Array[Any]=k match {
    case 0=>Array[Any](Int.MinValue,-7,-1,0,1,7,Int.MaxValue)
    case 1=>Array[Any](false,true)
    case 2=>Array[Any](Long.MinValue,-4294967297L,-1L,0L,1L,4294967297L,Long.MaxValue)
    case 3=>Array[Any](-Float.MaxValue,-java.lang.Float.MIN_VALUE,-0.0f,0.0f,java.lang.Float.MIN_VALUE,1.0f,Float.MaxValue,Float.PositiveInfinity,java.lang.Float.intBitsToFloat(0x7fc00001))
    case 4=>Array[Any](-Double.MaxValue,-java.lang.Double.MIN_VALUE,-0.0d,0.0d,java.lang.Double.MIN_VALUE,1.0d,Double.MaxValue,Double.PositiveInfinity,java.lang.Double.longBitsToDouble(0x7ff8000000000001L))
    case _=>throw new AssertionError()
  }
  private def key(v: Any): String=v match {
    case f: Float=>java.lang.Integer.toHexString(java.lang.Float.floatToRawIntBits(f))
    case d: Double=>java.lang.Long.toHexString(java.lang.Double.doubleToRawLongBits(d))
    case null=>"unit"
    case _=>v.toString
  }
  def main(args: Array[String]): Unit={
    val low=Array[Any](Int.MinValue,false,Long.MinValue,-0.0f,-0.0d);val high=Array[Any](Int.MaxValue,true,Long.MaxValue,java.lang.Float.MIN_VALUE,java.lang.Double.MIN_VALUE)
    val t=new Target();val r=new Reader();val h=new Holder(t)
    for(k <- 0 until 5;s <- 0 until 2;flag <- Array(false,true);other <- Array(false,true);initial <- values(k)){
      val xs=values(k);seed(k,s,r,h,initial);if(s==0){r.setFlag(flag);r.setOther(other)}else{h.setFlag(flag);h.setOther(other)}
      for(i <- xs.indices;m <- 0 until 11 if m<8||(m==8&&k<=1)||(m==9&&k==0)||(m==9&&k==4&&s==1)||(m==10&&k==0&&s==0)){
        val x=xs(i);val y=xs((i+1)%xs.length);val v=if(flag)x else initial;var left: Any=v;var right: Any=initial
        m match {
          case 1=>left=initial;right=v
          case 2|10=>left=if(flag)x else y;right=if(other)y else initial
          case 3=>left=if(if(flag)other else !other)(if(other)x else initial)else x
          case 4=>left=if(flag)low(k)else high(k)
          case 7=>right=if(other)initial else x
          case 8=>if(k==0){left=v.asInstanceOf[Int]+1;right=if(x.asInstanceOf[Int]!=0&&flag)100/x.asInstanceOf[Int]else initial}else{left = !v.asInstanceOf[Boolean];right=v.asInstanceOf[Boolean]&&other}
          case _=>()
        }
        val before=t.count();val result=call(k,m,s,r,h,t,x,y)
        check(key(result)==(if(m==7)"unit" else key(left)));check(key(first(k,t))==key(left));check(t.count()==before+1)
        if(m==5||(k==4&&m==9))check(t.wideSeen()==4294967297L)
        else if(m==6)check(java.lang.Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L)
        else check(key(second(k,t))==key(right))
      }
    }
    val outcomes=Array(Array("-100","7","100"),Array("-100","7","100"),Array("7","A","7"),Array("7","A","7"),Array("7","7","7"),Array("7","7","7"),Array("9","A","7"),Array("9","9","7"))
    val empty=new Holder(null)
    for(s <- 0 until 2;m <- 0 until 8;i <- 0 until 3;missing <- Array(false,true)){
      val before=t.count();val expected=if(missing&&outcomes(m)(i)!="A")"N" else outcomes(m)(i)
      val actual=try{trap(m,s,r,if(missing)empty else h,if(missing)null else t,i-1).toString}catch{case _: ArithmeticException=>"A";case _: NullPointerException=>"N"}
      check(actual==expected);val called=actual!="A"&&actual!="N";check(t.count()==before+(if(called)1 else 0))
      if(called){check(t.firstInt().toString==expected);check(t.secondInt()==0)}
    }
    r.setFlag(false);h.setFlag(false);r.setInt(999);h.setInt(999);val before=t.count()
    check(new Reader().chooseInt(100,t)==100);check(r.chooseInt(100,t)==999);check(new Holder(t).chooseInt(100)==100);check(h.chooseInt(100)==999);check(t.count()==before+4)
    val separate=new Target();check(new Holder(separate).chooseInt(-1)== -1);check(separate.count()==1);check(t.count()==before+4)
    println(s"OK $checks checks")
  }
}
