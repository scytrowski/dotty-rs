import example.*;
public final class JavaConsumer {
  static int checks;
  static void check(boolean v){checks++;if(!v)throw new AssertionError("check "+checks);}
  static Object call(int k,int m,int s,Reader r,Holder h,Target t,Object x,Object y){return switch(k){
    case 0->{int v=(Integer)x,w=(Integer)y;yield switch(m){
      case 0->s==0?r.chooseInt(v,t):h.chooseInt(v);
      case 1->s==0?r.secondInt(v,t):h.secondInt(v);
      case 2->s==0?r.bothInt(v,w,t):h.bothInt(v,w);
      case 3->s==0?r.nestedInt(v,t):h.nestedInt(v);
      case 4->s==0?r.literalInt(v,t):h.literalInt(v);
      case 5->s==0?r.wideInt(v,t):h.wideInt(v);
      case 6->s==0?r.tailInt(v,t):h.tailInt(v);
      case 7->{if(s==0)r.unitInt(v,t);else h.unitInt(v);yield null;}
      case 8->s==0?r.arithmeticInt(v,t):h.arithmeticInt(v);
      case 9->s==0?r.shadowInt(v,t):h.shadowInt(v);
      case 10->r.middleInt(v,t,w);
      default->throw new AssertionError();};}
    case 1->{boolean v=(Boolean)x,w=(Boolean)y;yield switch(m){
      case 0->s==0?r.chooseBoolean(v,t):h.chooseBoolean(v);
      case 1->s==0?r.secondBoolean(v,t):h.secondBoolean(v);
      case 2->s==0?r.bothBoolean(v,w,t):h.bothBoolean(v,w);
      case 3->s==0?r.nestedBoolean(v,t):h.nestedBoolean(v);
      case 4->s==0?r.literalBoolean(v,t):h.literalBoolean(v);
      case 5->s==0?r.wideBoolean(v,t):h.wideBoolean(v);
      case 6->s==0?r.tailBoolean(v,t):h.tailBoolean(v);
      case 7->{if(s==0)r.unitBoolean(v,t);else h.unitBoolean(v);yield null;}
      case 8->s==0?r.logicBoolean(v,t):h.logicBoolean(v);
      default->throw new AssertionError();};}
    case 2->{long v=(Long)x,w=(Long)y;yield switch(m){
      case 0->s==0?r.chooseLong(v,t):h.chooseLong(v);
      case 1->s==0?r.secondLong(v,t):h.secondLong(v);
      case 2->s==0?r.bothLong(v,w,t):h.bothLong(v,w);
      case 3->s==0?r.nestedLong(v,t):h.nestedLong(v);
      case 4->s==0?r.literalLong(v,t):h.literalLong(v);
      case 5->s==0?r.wideLong(v,t):h.wideLong(v);
      case 6->s==0?r.tailLong(v,t):h.tailLong(v);
      case 7->{if(s==0)r.unitLong(v,t);else h.unitLong(v);yield null;}
      default->throw new AssertionError();};}
    case 3->{float v=(Float)x,w=(Float)y;yield switch(m){
      case 0->s==0?r.chooseFloat(v,t):h.chooseFloat(v);
      case 1->s==0?r.secondFloat(v,t):h.secondFloat(v);
      case 2->s==0?r.bothFloat(v,w,t):h.bothFloat(v,w);
      case 3->s==0?r.nestedFloat(v,t):h.nestedFloat(v);
      case 4->s==0?r.literalFloat(v,t):h.literalFloat(v);
      case 5->s==0?r.wideFloat(v,t):h.wideFloat(v);
      case 6->s==0?r.tailFloat(v,t):h.tailFloat(v);
      case 7->{if(s==0)r.unitFloat(v,t);else h.unitFloat(v);yield null;}
      default->throw new AssertionError();};}
    case 4->{double v=(Double)x,w=(Double)y;yield switch(m){
      case 0->s==0?r.chooseDouble(v,t):h.chooseDouble(v);
      case 1->s==0?r.secondDouble(v,t):h.secondDouble(v);
      case 2->s==0?r.bothDouble(v,w,t):h.bothDouble(v,w);
      case 3->s==0?r.nestedDouble(v,t):h.nestedDouble(v);
      case 4->s==0?r.literalDouble(v,t):h.literalDouble(v);
      case 5->s==0?r.wideDouble(v,t):h.wideDouble(v);
      case 6->s==0?r.tailDouble(v,t):h.tailDouble(v);
      case 7->{if(s==0)r.unitDouble(v,t);else h.unitDouble(v);yield null;}
      case 9->h.wideLocalsDouble(4294967297L,-0.0d,v);
      default->throw new AssertionError();};}
    default->throw new AssertionError();};}
  static Object first(int k,Target t){return switch(k){case 0->(Object)t.firstInt();case 1->(Object)t.firstBoolean();case 2->(Object)t.firstLong();case 3->(Object)t.firstFloat();case 4->(Object)t.firstDouble();default->throw new AssertionError();};}
  static Object second(int k,Target t){return switch(k){case 0->(Object)t.secondInt();case 1->(Object)t.secondBoolean();case 2->(Object)t.secondLong();case 3->(Object)t.secondFloat();case 4->(Object)t.secondDouble();default->throw new AssertionError();};}
  static void seed(int k,int s,Reader r,Holder h,Object v){switch(k){
    case 0->{if(s==0)r.setInt((Integer)v);else h.setInt((Integer)v);}
    case 1->{if(s==0)r.setBoolean((Boolean)v);else h.setBoolean((Boolean)v);}
    case 2->{if(s==0)r.setLong((Long)v);else h.setLong((Long)v);}
    case 3->{if(s==0)r.setFloat((Float)v);else h.setFloat((Float)v);}
    case 4->{if(s==0)r.setDouble((Double)v);else h.setDouble((Double)v);}
    default->throw new AssertionError();}}
  static int trap(int m,int s,Reader r,Holder h,Target t,int x){return switch(m){
    case 0->s==0?r.exception0(x,t):h.exception0(x);
    case 1->s==0?r.exception1(x,t):h.exception1(x);
    case 2->s==0?r.exception2(x,t):h.exception2(x);
    case 3->s==0?r.exception3(x,t):h.exception3(x);
    case 4->s==0?r.exception4(x,t):h.exception4(x);
    case 5->s==0?r.exception5(x,t):h.exception5(x);
    case 6->s==0?r.exception6(x,t):h.exception6(x);
    case 7->s==0?r.exception7(x,t):h.exception7(x);
    default->throw new AssertionError();};}
  static Object[] values(int k){return switch(k){
    case 0->new Object[]{Integer.MIN_VALUE,-7,-1,0,1,7,Integer.MAX_VALUE};case 1->new Object[]{false,true};
    case 2->new Object[]{Long.MIN_VALUE,-4294967297L,-1L,0L,1L,4294967297L,Long.MAX_VALUE};
    case 3->new Object[]{-Float.MAX_VALUE,-Float.MIN_VALUE,-0.0f,0.0f,Float.MIN_VALUE,1.0f,Float.MAX_VALUE,Float.POSITIVE_INFINITY,Float.intBitsToFloat(0x7fc00001)};
    case 4->new Object[]{-Double.MAX_VALUE,-Double.MIN_VALUE,-0.0d,0.0d,Double.MIN_VALUE,1.0d,Double.MAX_VALUE,Double.POSITIVE_INFINITY,Double.longBitsToDouble(0x7ff8000000000001L)};default->throw new AssertionError();};}
  static String key(Object v){if(v instanceof Float f)return Integer.toHexString(Float.floatToRawIntBits(f));if(v instanceof Double d)return Long.toHexString(Double.doubleToRawLongBits(d));return v==null?"unit":v.toString();}
  public static void main(String[] args){
    Object[] low={Integer.MIN_VALUE,false,Long.MIN_VALUE,-0.0f,-0.0d},high={Integer.MAX_VALUE,true,Long.MAX_VALUE,Float.MIN_VALUE,Double.MIN_VALUE};
    Target t=new Target();Reader r=new Reader();Holder h=new Holder(t);
    for(int k=0;k<5;k++)for(int s=0;s<2;s++)for(boolean flag:new boolean[]{false,true})for(boolean other:new boolean[]{false,true})for(Object seed:values(k)){
      Object[] xs=values(k);seed(k,s,r,h,seed);if(s==0){r.setFlag(flag);r.setOther(other);}else{h.setFlag(flag);h.setOther(other);}
      for(int i=0;i<xs.length;i++)for(int m=0;m<11;m++){
        if(m>=8&&!((m==8&&k<=1)||(m==9&&k==0)||(m==9&&k==4&&s==1)||(m==10&&k==0&&s==0)))continue;
        Object x=xs[i],y=xs[(i+1)%xs.length],v=flag?x:seed,left=v,right=seed;
        switch(m){case 1->{left=seed;right=v;}case 2,10->{left=flag?x:y;right=other?y:seed;}
          case 3->left=(flag?other:!other)?(other?x:seed):x;case 4->left=flag?low[k]:high[k];case 7->right=other?seed:x;
          case 8->{if(k==0){left=(Integer)v+1;right=(Integer)x!=0&&flag?100/(Integer)x:seed;}else{left=!(Boolean)v;right=(Boolean)v&&other;}}default->{}}
        int before=t.count();Object result=call(k,m,s,r,h,t,x,y);
        check(key(result).equals(m==7?"unit":key(left)));check(key(first(k,t)).equals(key(left)));check(t.count()==before+1);
        if(m==5||(k==4&&m==9))check(t.wideSeen()==4294967297L);
        else if(m==6)check(Double.doubleToRawLongBits(t.tailSeen())==0x8000000000000000L);
        else check(key(second(k,t)).equals(key(right)));
      }
    }
    String[][] outcomes={{"-100","7","100"},{"-100","7","100"},{"7","A","7"},{"7","A","7"},{"7","7","7"},{"7","7","7"},{"9","A","7"},{"9","9","7"}};
    Holder empty=new Holder(null);
    for(int s=0;s<2;s++)for(int m=0;m<8;m++)for(int i=0;i<3;i++)for(boolean missing:new boolean[]{false,true}){
      int before=t.count();String expected=outcomes[m][i],actual;if(missing&&!expected.equals("A"))expected="N";
      try{actual=Integer.toString(trap(m,s,r,missing?empty:h,missing?null:t,i-1));}catch(ArithmeticException e){actual="A";}catch(NullPointerException e){actual="N";}
      check(actual.equals(expected));boolean called=!actual.equals("A")&&!actual.equals("N");check(t.count()==before+(called?1:0));
      if(called){check(Integer.toString(t.firstInt()).equals(expected));check(t.secondInt()==0);}
    }
    r.setFlag(false);h.setFlag(false);r.setInt(999);h.setInt(999);int before=t.count();
    check(new Reader().chooseInt(100,t)==100);check(r.chooseInt(100,t)==999);check(new Holder(t).chooseInt(100)==100);check(h.chooseInt(100)==999);check(t.count()==before+4);
    Target separate=new Target();check(new Holder(separate).chooseInt(-1)==-1);check(separate.count()==1);check(t.count()==before+4);
    System.out.println("OK "+checks+" checks");
  }
}
