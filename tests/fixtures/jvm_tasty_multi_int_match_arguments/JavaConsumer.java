import example.*;
public final class JavaConsumer {
  static int checks;
  static void check(boolean value){checks++;if(!value)throw new AssertionError("check "+checks);}
  static int arm(int key,boolean flag,boolean other){
    if(key==0)return flag?2:other?1:0;
    if(key==65536)return 0;
    if(key==Integer.MIN_VALUE)return 2;
    return key==Integer.MAX_VALUE&&flag?0:1;
  }
  public static void main(String[] args){
    Target t=new Target();Reader r=new Reader();Holder h=new Holder(t);
    for(int key:new int[]{Integer.MIN_VALUE,Integer.MAX_VALUE,-65536,-1,0,1,32767,-32769,65536})
    for(boolean flag:new boolean[]{false,true})for(boolean other:new boolean[]{false,true}){
      r.setKey(key);h.setKey(key);r.setFlag(flag);h.setFlag(flag);r.setOther(other);h.setOther(other);
      int arm=arm(key,flag,other);
      for(int x:new int[]{Integer.MIN_VALUE,0,Integer.MAX_VALUE}){
        int expected=arm==0?Integer.MIN_VALUE:arm==2?2147483647:x;
        int before=t.count();int result=r.callInt(x,t);
        check(result==expected);check(t.firstValueInt()==expected);check(t.secondValueInt()==x);check(t.count()==before+1);
        before=t.count();result=h.callInt(4294967297L,-0.0d,x);
        check(result==x);check(t.firstValueInt()==x);check(t.secondValueInt()==expected);check(t.count()==before+1);
      }
      for(boolean x:new boolean[]{false,true}){
        boolean expected=arm==0?false:arm==2?true:x;
        int before=t.count();boolean result=r.callBoolean(x,t);
        check(result==expected);check(t.firstValueBoolean()==expected);check(t.secondValueBoolean()==x);check(t.count()==before+1);
        before=t.count();result=h.callBoolean(4294967297L,-0.0d,x);
        check(result==x);check(t.firstValueBoolean()==x);check(t.secondValueBoolean()==expected);check(t.count()==before+1);
      }
      for(long x:new long[]{Long.MIN_VALUE,0L,Long.MAX_VALUE}){
        long expected=arm==0?Long.MIN_VALUE:arm==2?9223372036854775807L:x;
        int before=t.count();long result=r.callLong(x,t);
        check(result==expected);check(t.firstValueLong()==expected);check(t.secondValueLong()==x);check(t.count()==before+1);
        before=t.count();result=h.callLong(4294967297L,-0.0d,x);
        check(result==x);check(t.firstValueLong()==x);check(t.secondValueLong()==expected);check(t.count()==before+1);
      }
      for(float x:new float[]{-0.0f,Float.MIN_VALUE,Float.intBitsToFloat(0x7fc00001)}){
        float expected=arm==0?-0.0f:arm==2?1.4e-45f:x;
        int before=t.count();float result=r.callFloat(x,t);
        check(Float.floatToRawIntBits(result)==Float.floatToRawIntBits(expected));check(Float.floatToRawIntBits(t.firstValueFloat())==Float.floatToRawIntBits(expected));check(Float.floatToRawIntBits(t.secondValueFloat())==Float.floatToRawIntBits(x));check(t.count()==before+1);
        before=t.count();result=h.callFloat(4294967297L,-0.0d,x);
        check(Float.floatToRawIntBits(result)==Float.floatToRawIntBits(x));check(Float.floatToRawIntBits(t.firstValueFloat())==Float.floatToRawIntBits(x));check(Float.floatToRawIntBits(t.secondValueFloat())==Float.floatToRawIntBits(expected));check(t.count()==before+1);
      }
      for(double x:new double[]{-0.0d,Double.MIN_VALUE,Double.longBitsToDouble(0x7ff8000000000001L)}){
        double expected=arm==0?-0.0d:arm==2?4.9e-324:x;
        int before=t.count();double result=r.callDouble(x,t);
        check(Double.doubleToRawLongBits(result)==Double.doubleToRawLongBits(expected));check(Double.doubleToRawLongBits(t.firstValueDouble())==Double.doubleToRawLongBits(expected));check(Double.doubleToRawLongBits(t.secondValueDouble())==Double.doubleToRawLongBits(x));check(t.count()==before+1);
        before=t.count();result=h.callDouble(4294967297L,-0.0d,x);
        check(Double.doubleToRawLongBits(result)==Double.doubleToRawLongBits(x));check(Double.doubleToRawLongBits(t.firstValueDouble())==Double.doubleToRawLongBits(x));check(Double.doubleToRawLongBits(t.secondValueDouble())==Double.doubleToRawLongBits(expected));check(t.count()==before+1);
      }
      int before=t.count();r.putInt(-1,t);check(t.count()==before+1);check(t.firstValueInt()==(arm==0?Integer.MIN_VALUE:arm==2?Integer.MAX_VALUE:-1));
    }
    for(boolean flag:new boolean[]{false,true})for(int x:new int[]{0,1,2})for(boolean missing:new boolean[]{false,true}){
      r.setFlag(flag);int before=t.count();boolean arithmetic=x==0&&!flag;
      try {int result=r.trap(x,missing?null:t);check(!arithmetic&&!missing&&result==(x==0?7:x==1?9:11));}
      catch(ArithmeticException ex){check(arithmetic);}
      catch(NullPointerException ex){check(!arithmetic&&missing);}
      check(t.count()==before+(arithmetic||missing?0:1));
    }
    System.out.println("OK "+checks+" checks");
  }
}
