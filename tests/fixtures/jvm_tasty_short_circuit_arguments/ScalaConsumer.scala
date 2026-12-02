import example.*

object ScalaConsumer {
  private var checks=0
  private def check(value: Boolean): Unit={checks+=1;assert(value,s"check $checks")}
  private def stored(t: Target,before: Int,left: Boolean,right: Boolean): Unit={check(t.left()==left);check(t.right()==right);check(t.count()==before+1)}
  private def integer(m: Int,s: Int,r: Reader,h: Holder,t: Target,x: Int): Boolean=m match {
    case 0=>if(s==0)r.guardAnd(x,t)else h.guardAnd(x)
    case 1=>if(s==0)r.guardOr(x,t)else h.guardOr(x)
    case 2=>if(s==0)r.nestedOr(x,t)else h.nestedOr(x)
    case 3=>if(s==0)r.nestedAnd(x,t)else h.nestedAnd(x)
    case 4=>if(s==0)r.xor(x,t)else h.xor(x)
    case 5=>if(s==0)r.not(x,t)else h.not(x)
    case 6=>if(s==0)r.eq(x,t)else h.eq(x)
    case 7=>if(s==0)r.overflow(x,t)else h.overflow(x)
  }
  private def bool(m: Int,s: Int,r: Reader,h: Holder,t: Target,a: Boolean): Boolean=m match {
    case 0=>if(s==0)r.and(a,t)else h.and(a)
    case 1=>if(s==0)r.or(a,t)else h.or(a)
    case 2=>if(s==0)r.notAnd(a,t)else h.notAnd(a)
    case 3=>if(s==0)r.equalChain(a,t)else h.equalChain(a)
    case 4=>if(s==0)r.diffChain(a,t)else h.diffChain(a)
    case 5=>if(s==0)r.xorChain(a,t)else h.xorChain(a)
    case 6=>if(s==0)r.notChain(a,t)else h.notChain(a)
    case 7=>if(s==0)r.eqChain(a,t)else h.eqChain(a)
  }
  private def exceptional(m: Int,s: Int,r: Reader,h: Holder,t: Target,x: Int): Boolean=m match {
    case 0=>if(s==0)r.exception(x,t)else h.exception(x)
    case 1=>if(s==0)r.exceptionsFirst(x,t)else h.exceptionsFirst(x)
    case 2=>if(s==0)r.exceptionsSecond(x,t)else h.exceptionsSecond(x)
    case 3=>if(s==0)r.skipBoth(x,t)else h.skipBoth(x)
    case 4=>if(s==0)r.eagerAnd(x,t)else h.eagerAnd(x)
    case 5=>if(s==0)r.eagerOr(x,t)else h.eagerOr(x)
    case 6=>if(s==0)r.leftThrows(x,t)else h.leftThrows(x)
  }
  def main(args: Array[String]): Unit={
    val values=Array(Int.MinValue,-7,-1,0,1,7,Int.MaxValue)
    val t=new Target();val r=new Reader();val h=new Holder(t)
    for(s <- 0 until 2;seed <- values;x <- values;other <- Array(false,true)) {
      val flag=seed<0;val c=java.lang.Integer.compare(x,seed)
      if(s==0){r.setSeed(seed);r.setFlag(flag);r.setOther(other)}else{h.setSeed(seed);h.setFlag(flag);h.setOther(other)}
      val above=if(x==0)false else java.lang.Integer.compare(100/x,seed)>0
      val g=(x!=0)&above;val d=(x==0)|above
      val expected=Array(g,d,g||(c==0),d&&(c<=0),g!=(c==0),!d,d==(c<0),(java.lang.Integer.compare(x+1,seed)>0)&&(c<0))
      for(m <- 0 until 8){val before=t.count();check(integer(m,s,r,h,t,x)==(expected(m)!=other));stored(t,before,expected(m),other)}
      var before=t.count();check((if(s==0)r.second(x,t)else h.second(x))==(flag!=g));stored(t,before,flag,g)
      before=t.count();check((if(s==0)r.wide(x,t)else h.wide(x))==d);check(t.left()==d);check(t.wideSeen()==4294967297L);check(t.count()==before+1)
      before=t.count();check((if(s==0)r.tail(x,t)else h.tail(x))==g);check(t.left()==g);check(java.lang.Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L);check(t.count()==before+1)
      before=t.count();if(s==0)r.unit(x,t)else h.unit(x);stored(t,before,g,d)
      before=t.count();check((if(s==0)r.resultInt(x,t)else h.resultInt(x))==7);check(t.left()==g);check(t.count()==before+1)
      before=t.count();check((if(s==0)r.resultLong(x,t)else h.resultLong(x))==4294967297L);check(t.left()==g);check(t.count()==before+1)
      before=t.count();check(java.lang.Float.floatToRawIntBits(if(s==0)r.resultFloat(x,t)else h.resultFloat(x))==0x80000000);check(t.left()==g);check(t.count()==before+1)
      before=t.count();check(java.lang.Double.doubleToRawLongBits(if(s==0)r.resultDouble(x,t)else h.resultDouble(x))==0x8000000000000000L);check(t.left()==g);check(t.count()==before+1)
      val y = -x;val left=x!=0&&java.lang.Integer.compare(100/x,y)>0;val right=y==0||java.lang.Integer.compare(100/y,seed)>0
      before=t.count();check((if(s==0)r.both(x,y,t)else h.both(x,y))==(left!=right));stored(t,before,left,right)
      if(s==0){before=t.count();check(r.middle(x,t,y)==(left!=right));stored(t,before,left,right)}
      else{before=t.count();check(h.wideLocals(4294967297L,-0.0d,x)==g);check(t.left()==g);check(t.wideSeen()==4294967297L);check(t.count()==before+1)}
      val a=(x&1)!=0;before=t.count();check((if(s==0)r.mixed(x,a,t)else h.mixed(x,a))==(g!=(a|flag)));stored(t,before,g,a|flag)
      val shadowRight=x==0||c==0;before=t.count();check((if(s==0)r.shadow(x,t)else h.shadow(x))==(g!=shadowRight));stored(t,before,g,shadowRight)
      before=t.count();check((if(s==0)r.fields(t)else h.fields())!=(flag&other));stored(t,before,true,flag&other)
    }
    val truth=Array(Array(false,false,false,true),Array(false,true,true,true),Array(false,false,true,false),Array(true,false,false,true),
      Array(false,true,true,false),Array(false,true,true,false),Array(true,false,true,true),Array(true,false,false,true))
    for(s <- 0 until 2;flag <- Array(false,true);a <- Array(false,true);other <- Array(false,true)) {
      if(s==0){r.setFlag(flag);r.setOther(other)}else{h.setFlag(flag);h.setOther(other)}
      val column=(if(flag)2 else 0)+(if(a)1 else 0)
      for(m <- 0 until 8){val before=t.count();val expected=truth(m)(column);check(bool(m,s,r,h,t,a)==(expected!=other));stored(t,before,expected,other)}
    }
    r.setSeed(7);h.setSeed(7);r.setOther(false);h.setOther(false);val empty=new Holder(null)
    for(s <- 0 until 2;m <- 0 until 7;x <- Array(-1,0,1);missing <- Array(false,true)) {
      val before=t.count();val arithmetic=x==0&&m!=3;val above=x!=0&&100/x>7
      val left=Array(false,above,false,false,false,true,false);val right=Array(false,true,above,true,false,false,false)
      try{val result=exceptional(m,s,r,if(missing)empty else h,if(missing)null else t,x);check(!arithmetic && !missing);check(result==(left(m)!=right(m)));stored(t,before,left(m),right(m))}
      catch {
        case _: ArithmeticException=>check(arithmetic);check(t.count()==before)
        case _: NullPointerException=>check(!arithmetic&&missing);check(t.count()==before)
      }
    }
    var before=t.count();check(new Reader().fields(t));stored(t,before,true,false)
    before=t.count();check(new Holder(t).fields());stored(t,before,true,false)
    val separate=new Target();check(new Holder(separate).fields());check(separate.count()==1);check(t.count()==before+1)
    println(s"OK $checks checks")
  }
}
