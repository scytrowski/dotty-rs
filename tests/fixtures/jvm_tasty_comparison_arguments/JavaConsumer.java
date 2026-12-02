import example.*;

public final class JavaConsumer {
  static int checks;
  static void check(boolean value) { checks++; if (!value) throw new AssertionError("check " + checks); }
  static boolean call(int m,int style,Reader r,Holder h,Target t,int x) {
    return switch(m) {
      case 0 -> style == 0 ? r.lt(x,t) : h.lt(x);
      case 1 -> style == 0 ? r.le(x,t) : h.le(x);
      case 2 -> style == 0 ? r.gt(x,t) : h.gt(x);
      case 3 -> style == 0 ? r.ge(x,t) : h.ge(x);
      case 4 -> style == 0 ? r.eq(x,t) : h.eq(x);
      case 5 -> style == 0 ? r.ne(x,t) : h.ne(x);
      case 6 -> style == 0 ? r.overflow(x,t) : h.overflow(x);
      case 7 -> style == 0 ? r.nested(x,t) : h.nested(x);
      case 8 -> style == 0 ? r.divide(x,t) : h.divide(x);
      case 9 -> style == 0 ? r.compare(x,t) : h.compare(x);
      default -> throw new AssertionError();
    };
  }
  public static void main(String[] args) {
    int[] values = {Integer.MIN_VALUE,-7,-1,0,1,7,Integer.MAX_VALUE};
    Target t = new Target(); Reader r = new Reader(); Holder h = new Holder(t);
    for(int style=0;style<2;style++) for(int seed:values) for(int x:values) for(boolean other:new boolean[]{false,true}) {
      boolean flag = seed < 0; int c = Integer.compare(x,seed);
      if(style == 0) {r.setSeed(seed);r.setFlag(flag);r.setOther(other);} else {h.setSeed(seed);h.setFlag(flag);h.setOther(other);}
      boolean[] expected = {c<0,c<=0,c>0,c>=0,c==0,c!=0,Integer.compare(x+1,seed)>0,c<=0,x/2<=seed%3,false};
      for(int m=0;m<10;m++) {
        int before=t.count(); check(call(m,style,r,h,t,x) == (expected[m]!=other));
        check(t.left()==expected[m]);check(t.right()==other);check(t.count()==before+1);
      }
      int before=t.count(); check((style==0?r.second(x,t):h.second(x)) == (flag!=(c<0)));
      check(t.left()==flag);check(t.right()==(c<0));check(t.count()==before+1);
      before=t.count();boolean overflow=Integer.compare(x+1,seed)>=0;
      check((style==0?r.wide(x,t):h.wide(x))==overflow);check(t.left()==overflow);check(t.wideSeen()==4294967297L);check(t.count()==before+1);
      before=t.count();check((style==0?r.tail(x,t):h.tail(x))==(c!=0));check(t.left()==(c!=0));
      check(Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L);check(t.count()==before+1);
      before=t.count();if(style==0)r.unit(x,t);else h.unit(x);
      check(t.left()==(c<0));check(t.right()==(c>=0));check(t.count()==before+1);
      before=t.count();check((style==0?r.resultInt(x,t):h.resultInt(x))==7);check(t.left()==(c==0));check(t.count()==before+1);
      before=t.count();check((style==0?r.resultLong(x,t):h.resultLong(x))==4294967297L);check(t.left()==(c==0));check(t.count()==before+1);
      before=t.count();check(Float.floatToRawIntBits(style==0?r.resultFloat(x,t):h.resultFloat(x))==0x80000000);check(t.left()==(c==0));check(t.count()==before+1);
      before=t.count();check(Double.doubleToRawLongBits(style==0?r.resultDouble(x,t):h.resultDouble(x))==0x8000000000000000L);check(t.left()==(c==0));check(t.count()==before+1);
      int y=-x;boolean left=Integer.compare(x,y)<0;
      before=t.count();check((style==0?r.both(x,y,t):h.both(x,y))==(left!=(c==0)));check(t.left()==left);check(t.right()==(c==0));check(t.count()==before+1);
      if(style==0) {before=t.count();check(r.middle(x,t,y)==(left!=(c==0)));check(t.left()==left);check(t.right()==(c==0));check(t.count()==before+1);}
      boolean a=(x&1)!=0;before=t.count();check((style==0?r.mixed(x,a,t):h.mixed(x,a))==((c>0)!=(a!=flag)));
      check(t.left()==(c>0));check(t.right()==(a!=flag));check(t.count()==before+1);
      before=t.count();check((style==0?r.shadow(x,t):h.shadow(x))==((c==0)!=(c<0)));check(t.left()==(c==0));check(t.right()==(c<0));check(t.count()==before+1);
      before=t.count();check((style==0?r.fields(t):h.fields())==((seed>0)!=(flag==other)));check(t.left()==(seed>0));check(t.right()==(flag==other));check(t.count()==before+1);
      if(x!=0) {before=t.count();check((style==0?r.exception(x,t):h.exception(x))==((100/x>seed)!=(c<0)));check(t.left()==(100/x>seed));check(t.right()==(c<0));check(t.count()==before+1);}
    }
    boolean[][] truth={{true,false,false,true},{false,true,true,false},{false,false,false,false}};
    for(int style=0;style<2;style++) for(boolean flag:new boolean[]{false,true}) for(boolean a:new boolean[]{false,true}) for(boolean other:new boolean[]{false,true}) {
      if(style==0){r.setFlag(flag);r.setOther(other);}else{h.setFlag(flag);h.setOther(other);}
      int column=(flag?2:0)+(a?1:0);
      for(int m=0;m<3;m++) {
        int before=t.count();boolean result=switch(m){case 0->style==0?r.boolEq(a,t):h.boolEq(a);case 1->style==0?r.boolNe(a,t):h.boolNe(a);default->style==0?r.boolNested(a,t):h.boolNested(a);};
        check(result==(truth[m][column]!=other));check(t.left()==truth[m][column]);check(t.right()==other);check(t.count()==before+1);
      }
    }
    Holder empty=new Holder(null);
    for(int style=0;style<2;style++) for(int mode=0;mode<5;mode++) {
      int before=t.count();
      try {
        switch(mode) {
          case 0->{if(style==0)r.exception(0,t);else h.exception(0);}
          case 1->{if(style==0)r.exceptionsFirst(0,t);else h.exceptionsFirst(0);}
          case 2->{if(style==0)r.exceptionsSecond(0,t);else h.exceptionsSecond(0);}
          case 3->{if(style==0)r.exception(0,null);else empty.exception(0);}
          default->{if(style==0)r.exceptionsSecond(0,null);else empty.exceptionsSecond(0);}
        }
        throw new AssertionError();
      }catch(ArithmeticException expected){check(true);}check(t.count()==before);
    }
    int before=t.count();
    try{r.lt(1,null);throw new AssertionError();}catch(NullPointerException expected){check(true);}check(t.count()==before);
    try{empty.nested(1);throw new AssertionError();}catch(NullPointerException expected){check(true);}check(t.count()==before);
    check(new Reader().fields(t));check(t.left());check(!t.right());check(t.count()==before+1);
    check(new Holder(t).fields());check(t.left());check(!t.right());check(t.count()==before+2);
    Target separate=new Target();check(new Holder(separate).fields());check(separate.count()==1);check(t.count()==before+2);
    System.out.println("OK "+checks+" checks");
  }
}
