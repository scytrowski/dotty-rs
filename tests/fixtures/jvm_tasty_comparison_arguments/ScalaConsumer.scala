import example.*

object ScalaConsumer {
  private var checks = 0
  private def check(value: Boolean): Unit = { checks += 1; assert(value,s"check $checks") }
  private def call(m: Int,style: Int,r: Reader,h: Holder,t: Target,x: Int): Boolean = m match {
    case 0 => if (style == 0) r.lt(x,t) else h.lt(x)
    case 1 => if (style == 0) r.le(x,t) else h.le(x)
    case 2 => if (style == 0) r.gt(x,t) else h.gt(x)
    case 3 => if (style == 0) r.ge(x,t) else h.ge(x)
    case 4 => if (style == 0) r.eq(x,t) else h.eq(x)
    case 5 => if (style == 0) r.ne(x,t) else h.ne(x)
    case 6 => if (style == 0) r.overflow(x,t) else h.overflow(x)
    case 7 => if (style == 0) r.nested(x,t) else h.nested(x)
    case 8 => if (style == 0) r.divide(x,t) else h.divide(x)
    case 9 => if (style == 0) r.compare(x,t) else h.compare(x)
  }
  def main(args: Array[String]): Unit = {
    val values=Array(Int.MinValue,-7,-1,0,1,7,Int.MaxValue)
    val t=new Target();val r=new Reader();val h=new Holder(t)
    for(style <- 0 until 2; seed <- values; x <- values; other <- Array(false,true)) {
      val flag=seed<0;val c=java.lang.Integer.compare(x,seed)
      if(style==0){r.setSeed(seed);r.setFlag(flag);r.setOther(other)}else{h.setSeed(seed);h.setFlag(flag);h.setOther(other)}
      val expected=Array(c<0,c<=0,c>0,c>=0,c==0,c!=0,java.lang.Integer.compare(x+1,seed)>0,c<=0,x/2<=seed%3,false)
      for(m <- 0 until 10) {
        val before=t.count();check(call(m,style,r,h,t,x)==(expected(m)!=other))
        check(t.left()==expected(m));check(t.right()==other);check(t.count()==before+1)
      }
      var before=t.count();check((if(style==0)r.second(x,t)else h.second(x))==(flag!=(c<0)))
      check(t.left()==flag);check(t.right()==(c<0));check(t.count()==before+1)
      before=t.count();val overflow=java.lang.Integer.compare(x+1,seed)>=0
      check((if(style==0)r.wide(x,t)else h.wide(x))==overflow);check(t.left()==overflow);check(t.wideSeen()==4294967297L);check(t.count()==before+1)
      before=t.count();check((if(style==0)r.tail(x,t)else h.tail(x))==(c!=0));check(t.left()==(c!=0))
      check(java.lang.Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L);check(t.count()==before+1)
      before=t.count();if(style==0)r.unit(x,t)else h.unit(x)
      check(t.left()==(c<0));check(t.right()==(c>=0));check(t.count()==before+1)
      before=t.count();check((if(style==0)r.resultInt(x,t)else h.resultInt(x))==7);check(t.left()==(c==0));check(t.count()==before+1)
      before=t.count();check((if(style==0)r.resultLong(x,t)else h.resultLong(x))==4294967297L);check(t.left()==(c==0));check(t.count()==before+1)
      before=t.count();check(java.lang.Float.floatToRawIntBits(if(style==0)r.resultFloat(x,t)else h.resultFloat(x))==0x80000000);check(t.left()==(c==0));check(t.count()==before+1)
      before=t.count();check(java.lang.Double.doubleToRawLongBits(if(style==0)r.resultDouble(x,t)else h.resultDouble(x))==0x8000000000000000L);check(t.left()==(c==0));check(t.count()==before+1)
      val y = -x;val left=java.lang.Integer.compare(x,y)<0
      before=t.count();check((if(style==0)r.both(x,y,t)else h.both(x,y))==(left!=(c==0)));check(t.left()==left);check(t.right()==(c==0));check(t.count()==before+1)
      if(style==0){before=t.count();check(r.middle(x,t,y)==(left!=(c==0)));check(t.left()==left);check(t.right()==(c==0));check(t.count()==before+1)}
      val a=(x&1)!=0;before=t.count();check((if(style==0)r.mixed(x,a,t)else h.mixed(x,a))==((c>0)!=(a!=flag)))
      check(t.left()==(c>0));check(t.right()==(a!=flag));check(t.count()==before+1)
      before=t.count();check((if(style==0)r.shadow(x,t)else h.shadow(x))==((c==0)!=(c<0)));check(t.left()==(c==0));check(t.right()==(c<0));check(t.count()==before+1)
      before=t.count();check((if(style==0)r.fields(t)else h.fields())==((seed>0)!=(flag==other)));check(t.left()==(seed>0));check(t.right()==(flag==other));check(t.count()==before+1)
      if(x!=0){before=t.count();check((if(style==0)r.exception(x,t)else h.exception(x))==((100/x>seed)!=(c<0)));check(t.left()==(100/x>seed));check(t.right()==(c<0));check(t.count()==before+1)}
    }
    val truth=Array(Array(true,false,false,true),Array(false,true,true,false),Array(false,false,false,false))
    for(style <- 0 until 2;flag <- Array(false,true);a <- Array(false,true);other <- Array(false,true)) {
      if(style==0){r.setFlag(flag);r.setOther(other)}else{h.setFlag(flag);h.setOther(other)}
      val column=(if(flag)2 else 0)+(if(a)1 else 0)
      for(m <- 0 until 3) {
        val before=t.count();val result=m match {
          case 0=>if(style==0)r.boolEq(a,t)else h.boolEq(a)
          case 1=>if(style==0)r.boolNe(a,t)else h.boolNe(a)
          case 2=>if(style==0)r.boolNested(a,t)else h.boolNested(a)
        }
        check(result==(truth(m)(column)!=other));check(t.left()==truth(m)(column));check(t.right()==other);check(t.count()==before+1)
      }
    }
    val empty=new Holder(null)
    for(style <- 0 until 2;mode <- 0 until 5) {
      val before=t.count()
      try {
        mode match {
          case 0=>if(style==0)r.exception(0,t)else h.exception(0)
          case 1=>if(style==0)r.exceptionsFirst(0,t)else h.exceptionsFirst(0)
          case 2=>if(style==0)r.exceptionsSecond(0,t)else h.exceptionsSecond(0)
          case 3=>if(style==0)r.exception(0,null)else empty.exception(0)
          case 4=>if(style==0)r.exceptionsSecond(0,null)else empty.exceptionsSecond(0)
        }
        assert(false)
      }catch{case _: ArithmeticException=>check(true)};check(t.count()==before)
    }
    val before=t.count()
    try{r.lt(1,null);assert(false)}catch{case _: NullPointerException=>check(true)};check(t.count()==before)
    try{empty.nested(1);assert(false)}catch{case _: NullPointerException=>check(true)};check(t.count()==before)
    check(new Reader().fields(t));check(t.left());check(!t.right());check(t.count()==before+1)
    check(new Holder(t).fields());check(t.left());check(!t.right());check(t.count()==before+2)
    val separate=new Target();check(new Holder(separate).fields());check(separate.count()==1);check(t.count()==before+2)
    println(s"OK $checks checks")
  }
}
