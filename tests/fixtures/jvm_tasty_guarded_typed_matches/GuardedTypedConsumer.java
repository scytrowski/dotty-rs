import example.*;
public final class GuardedTypedConsumer {
  static int checks;
  static void check(boolean value){checks++;if(!value)throw new AssertionError("check "+checks);}
  static boolean same(float a,float b){return Float.isNaN(b)?Float.isNaN(a):Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean same(double a,double b){return Double.isNaN(b)?Double.isNaN(a):Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  public static void main(String[] args){
    Target t=new Target();Reader r=new Reader();
    for(boolean flag:new boolean[]{false,true})for(boolean other:new boolean[]{false,true})for(boolean guard:new boolean[]{false,true})for(boolean missing:new boolean[]{false,true}){
      r.setFlag(flag);r.setOther(other);r.setGuard(guard);Target receiver=missing?null:t;
      Holder h=new Holder(receiver);h.setKey(0);h.setFlag(flag);h.setOther(other);h.setGuard(guard);
      boolean arithmetic=!flag&&!other&&guard,success=!arithmetic&&!missing;
      for(int x:new int[]{Integer.MIN_VALUE,-1,0,1,Integer.MAX_VALUE}){
        int before=t.count();int a=t.firstValueInt(),b=t.secondValueInt(),expected=flag?Integer.MAX_VALUE:other?Integer.MIN_VALUE:x;
        try{check(r.chooseInt(x,receiver)==expected&&success);}
        catch(ArithmeticException ex){check(arithmetic);}catch(NullPointerException ex){check(!arithmetic&&missing);}
        check(t.count()==before+(success?1:0));check(t.firstValueInt()==(success?expected:a));check(t.secondValueInt()==(success?x:b));
        before=t.count();a=t.firstValueInt();b=t.secondValueInt();expected=guard?x:flag?Integer.MAX_VALUE:other?x:Integer.MIN_VALUE;
        try{check(h.callInt(4294967297L,-0.0d,x)==x&&!missing);}catch(NullPointerException ex){check(missing);}
        check(t.count()==before+(missing?0:1));check(t.firstValueInt()==(missing?a:x));check(t.secondValueInt()==(missing?b:expected));
      }
      for(boolean x:new boolean[]{false,true}){
        int before=t.count();boolean a=t.firstValueBoolean(),b=t.secondValueBoolean(),expected=flag?true:other?false:x;
        try{check(r.chooseBoolean(x,receiver)==expected&&success);}
        catch(ArithmeticException ex){check(arithmetic);}catch(NullPointerException ex){check(!arithmetic&&missing);}
        check(t.count()==before+(success?1:0));check(t.firstValueBoolean()==(success?expected:a));check(t.secondValueBoolean()==(success?x:b));
      }
      for(long x:new long[]{Long.MIN_VALUE,-1,0,1,Long.MAX_VALUE}){
        int before=t.count();long a=t.firstValueLong(),b=t.secondValueLong(),expected=flag?Long.MAX_VALUE:other?Long.MIN_VALUE:x;
        try{check(r.chooseLong(x,receiver)==expected&&success);}
        catch(ArithmeticException ex){check(arithmetic);}catch(NullPointerException ex){check(!arithmetic&&missing);}
        check(t.count()==before+(success?1:0));check(t.firstValueLong()==(success?expected:a));check(t.secondValueLong()==(success?x:b));
      }
      for(float x:new float[]{Float.NEGATIVE_INFINITY,-Float.MAX_VALUE,-Float.MIN_VALUE,-0.0f,0.0f,Float.MIN_VALUE,Float.MAX_VALUE,Float.POSITIVE_INFINITY,Float.intBitsToFloat(0x7fc00123)}){
        int before=t.count();float a=t.firstValueFloat(),b=t.secondValueFloat(),expected=flag?Float.MIN_VALUE:other?-0.0f:x;
        try{check(same(r.chooseFloat(x,receiver),expected)&&success);}
        catch(ArithmeticException ex){check(arithmetic);}catch(NullPointerException ex){check(!arithmetic&&missing);}
        check(t.count()==before+(success?1:0));check(same(t.firstValueFloat(),(success?expected:a)));check(same(t.secondValueFloat(),(success?x:b)));
      }
      for(double x:new double[]{Double.NEGATIVE_INFINITY,-Double.MAX_VALUE,-Double.MIN_VALUE,-0.0d,0.0d,Double.MIN_VALUE,Double.MAX_VALUE,Double.POSITIVE_INFINITY,Double.longBitsToDouble(0x7ff8000000000123L)}){
        int before=t.count();double a=t.firstValueDouble(),b=t.secondValueDouble(),expected=flag?Double.MIN_VALUE:other?-0.0d:x;
        try{check(same(r.chooseDouble(x,receiver),expected)&&success);}
        catch(ArithmeticException ex){check(arithmetic);}catch(NullPointerException ex){check(!arithmetic&&missing);}
        check(t.count()==before+(success?1:0));check(same(t.firstValueDouble(),(success?expected:a)));check(same(t.secondValueDouble(),(success?x:b)));
      }
      for(boolean x:new boolean[]{false,true}){
        int before=t.count(),a=t.firstValueInt(),b=t.secondValueInt(),expected=x&&flag?7:other?9:x?11:13;
        try{check(r.mixed(x,receiver)==expected&&!missing);}catch(NullPointerException ex){check(missing);}
        check(t.count()==before+(missing?0:1));check(t.firstValueInt()==(missing?a:expected));check(t.secondValueInt()==(missing?b:0));
      }
    }
    System.out.println("OK "+checks+" checks");
  }
}
