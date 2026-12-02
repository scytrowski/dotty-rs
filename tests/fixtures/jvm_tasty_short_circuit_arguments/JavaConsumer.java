import example.*;

public final class JavaConsumer {
  static int checks;
  static void check(boolean value) {checks++;if(!value)throw new AssertionError("check "+checks);}
  static void stored(Target t,int before,boolean left,boolean right) {check(t.left()==left);check(t.right()==right);check(t.count()==before+1);}
  static boolean integer(int m,int s,Reader r,Holder h,Target t,int x) {
    return switch(m) {
      case 0->s==0?r.guardAnd(x,t):h.guardAnd(x);case 1->s==0?r.guardOr(x,t):h.guardOr(x);
      case 2->s==0?r.nestedOr(x,t):h.nestedOr(x);case 3->s==0?r.nestedAnd(x,t):h.nestedAnd(x);
      case 4->s==0?r.xor(x,t):h.xor(x);case 5->s==0?r.not(x,t):h.not(x);
      case 6->s==0?r.eq(x,t):h.eq(x);case 7->s==0?r.overflow(x,t):h.overflow(x);
      default->throw new AssertionError();
    };
  }
  static boolean bool(int m,int s,Reader r,Holder h,Target t,boolean a) {
    return switch(m) {
      case 0->s==0?r.and(a,t):h.and(a);case 1->s==0?r.or(a,t):h.or(a);
      case 2->s==0?r.notAnd(a,t):h.notAnd(a);case 3->s==0?r.equalChain(a,t):h.equalChain(a);
      case 4->s==0?r.diffChain(a,t):h.diffChain(a);case 5->s==0?r.xorChain(a,t):h.xorChain(a);
      case 6->s==0?r.notChain(a,t):h.notChain(a);case 7->s==0?r.eqChain(a,t):h.eqChain(a);
      default->throw new AssertionError();
    };
  }
  static boolean exceptional(int m,int s,Reader r,Holder h,Target t,int x) {
    return switch(m) {
      case 0->s==0?r.exception(x,t):h.exception(x);case 1->s==0?r.exceptionsFirst(x,t):h.exceptionsFirst(x);
      case 2->s==0?r.exceptionsSecond(x,t):h.exceptionsSecond(x);case 3->s==0?r.skipBoth(x,t):h.skipBoth(x);
      case 4->s==0?r.eagerAnd(x,t):h.eagerAnd(x);case 5->s==0?r.eagerOr(x,t):h.eagerOr(x);
      case 6->s==0?r.leftThrows(x,t):h.leftThrows(x);default->throw new AssertionError();
    };
  }
  public static void main(String[] args) {
    int[] values={Integer.MIN_VALUE,-7,-1,0,1,7,Integer.MAX_VALUE};
    Target t=new Target();Reader r=new Reader();Holder h=new Holder(t);
    for(int s=0;s<2;s++)for(int seed:values)for(int x:values)for(boolean other:new boolean[]{false,true}) {
      boolean flag=seed<0;int c=Integer.compare(x,seed);
      if(s==0){r.setSeed(seed);r.setFlag(flag);r.setOther(other);}else{h.setSeed(seed);h.setFlag(flag);h.setOther(other);}
      boolean above=x==0?false:Integer.compare(100/x,seed)>0,g=(x!=0)&above,d=(x==0)|above;
      boolean[] expected={g,d,g||(c==0),d&&(c<=0),g!=(c==0),!d,d==(c<0),(Integer.compare(x+1,seed)>0)&&(c<0)};
      for(int m=0;m<8;m++){int before=t.count();check(integer(m,s,r,h,t,x)==(expected[m]!=other));stored(t,before,expected[m],other);}
      int before=t.count();check((s==0?r.second(x,t):h.second(x))==(flag!=g));stored(t,before,flag,g);
      before=t.count();check((s==0?r.wide(x,t):h.wide(x))==d);check(t.left()==d);check(t.wideSeen()==4294967297L);check(t.count()==before+1);
      before=t.count();check((s==0?r.tail(x,t):h.tail(x))==g);check(t.left()==g);check(Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L);check(t.count()==before+1);
      before=t.count();if(s==0)r.unit(x,t);else h.unit(x);stored(t,before,g,d);
      before=t.count();check((s==0?r.resultInt(x,t):h.resultInt(x))==7);check(t.left()==g);check(t.count()==before+1);
      before=t.count();check((s==0?r.resultLong(x,t):h.resultLong(x))==4294967297L);check(t.left()==g);check(t.count()==before+1);
      before=t.count();check(Float.floatToRawIntBits(s==0?r.resultFloat(x,t):h.resultFloat(x))==0x80000000);check(t.left()==g);check(t.count()==before+1);
      before=t.count();check(Double.doubleToRawLongBits(s==0?r.resultDouble(x,t):h.resultDouble(x))==0x8000000000000000L);check(t.left()==g);check(t.count()==before+1);
      int y=-x;boolean left=x!=0&&Integer.compare(100/x,y)>0,right=y==0||Integer.compare(100/y,seed)>0;
      before=t.count();check((s==0?r.both(x,y,t):h.both(x,y))==(left!=right));stored(t,before,left,right);
      if(s==0){before=t.count();check(r.middle(x,t,y)==(left!=right));stored(t,before,left,right);}
      else{before=t.count();check(h.wideLocals(4294967297L,-0.0d,x)==g);check(t.left()==g);check(t.wideSeen()==4294967297L);check(t.count()==before+1);}
      boolean a=(x&1)!=0;before=t.count();check((s==0?r.mixed(x,a,t):h.mixed(x,a))==(g!=(a|flag)));stored(t,before,g,a|flag);
      right=x==0||c==0;before=t.count();check((s==0?r.shadow(x,t):h.shadow(x))==(g!=right));stored(t,before,g,right);
      before=t.count();check((s==0?r.fields(t):h.fields())!= (flag&other));stored(t,before,true,flag&other);
    }
    boolean[][] truth={{false,false,false,true},{false,true,true,true},{false,false,true,false},{true,false,false,true},
      {false,true,true,false},{false,true,true,false},{true,false,true,true},{true,false,false,true}};
    for(int s=0;s<2;s++)for(boolean flag:new boolean[]{false,true})for(boolean a:new boolean[]{false,true})for(boolean other:new boolean[]{false,true}) {
      if(s==0){r.setFlag(flag);r.setOther(other);}else{h.setFlag(flag);h.setOther(other);}
      int column=(flag?2:0)+(a?1:0);
      for(int m=0;m<8;m++){int before=t.count();boolean expected=truth[m][column];check(bool(m,s,r,h,t,a)==(expected!=other));stored(t,before,expected,other);}
    }
    r.setSeed(7);h.setSeed(7);r.setOther(false);h.setOther(false);Holder empty=new Holder(null);
    for(int s=0;s<2;s++)for(int m=0;m<7;m++)for(int x:new int[]{-1,0,1})for(boolean missing:new boolean[]{false,true}) {
      int before=t.count();boolean arithmetic=x==0&&m!=3,above=x!=0&&100/x>7;
      boolean[] left={false,above,false,false,false,true,false},right={false,true,above,true,false,false,false};
      try{boolean result=exceptional(m,s,r,missing?empty:h,missing?null:t,x);check(!arithmetic&&!missing);check(result==(left[m]!=right[m]));stored(t,before,left[m],right[m]);}
      catch(ArithmeticException expected){check(arithmetic);check(t.count()==before);}
      catch(NullPointerException expected){check(!arithmetic&&missing);check(t.count()==before);}
    }
    int before=t.count();check(new Reader().fields(t));stored(t,before,true,false);
    before=t.count();check(new Holder(t).fields());stored(t,before,true,false);
    Target separate=new Target();check(new Holder(separate).fields());check(separate.count()==1);check(t.count()==before+1);
    System.out.println("OK "+checks+" checks");
  }
}
