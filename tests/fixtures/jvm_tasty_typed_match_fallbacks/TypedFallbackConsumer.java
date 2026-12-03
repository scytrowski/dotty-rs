import example.*;
public final class TypedFallbackConsumer {
  static int checks;
  static void check(boolean value){checks++;if(!value)throw new AssertionError("check "+checks);}
  static boolean same(float a,float b){return Float.isNaN(b)?Float.isNaN(a):Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean same(double a,double b){return Double.isNaN(b)?Double.isNaN(a):Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  public static void main(String[] args){
    Target t=new Target();Reader r=new Reader();
    for(int x:new int[]{Integer.MIN_VALUE,-1,0,1,Integer.MAX_VALUE}){int before=t.count();check(r.soleInt(x,t)==x);check(t.firstValueInt()==x);check(t.secondValueInt()==x);check(t.count()==before+1);}
    for(boolean x:new boolean[]{false,true}){int before=t.count();check(r.soleBoolean(x,t)==x);check(t.firstValueBoolean()==x);check(t.secondValueBoolean()==x);check(t.count()==before+1);}
    for(long x:new long[]{Long.MIN_VALUE,-1,0,1,Long.MAX_VALUE}){int before=t.count();check(r.soleLong(x,t)==x);check(t.firstValueLong()==x);check(t.secondValueLong()==x);check(t.count()==before+1);}
    for(float x:new float[]{Float.NEGATIVE_INFINITY,-Float.MAX_VALUE,-Float.MIN_VALUE,-0.0f,0.0f,Float.MIN_VALUE,Float.MAX_VALUE,Float.POSITIVE_INFINITY,Float.intBitsToFloat(0x7fc00123)}){int before=t.count();check(same(r.soleFloat(x,t),x));check(same(t.firstValueFloat(),x));check(same(t.secondValueFloat(),x));check(t.count()==before+1);}
    for(double x:new double[]{Double.NEGATIVE_INFINITY,-Double.MAX_VALUE,-Double.MIN_VALUE,-0.0d,0.0d,Double.MIN_VALUE,Double.MAX_VALUE,Double.POSITIVE_INFINITY,Double.longBitsToDouble(0x7ff8000000000123L)}){int before=t.count();check(same(r.soleDouble(x,t),x));check(same(t.firstValueDouble(),x));check(same(t.secondValueDouble(),x));check(t.count()==before+1);}
    for(int x:new int[]{0,-1,1,Integer.MIN_VALUE,Integer.MAX_VALUE})for(boolean missing:new boolean[]{false,true}){
      int before=t.count();try{check(r.selectorTrap(x,missing?null:t)==7&&x!=0&&!missing);}
      catch(ArithmeticException ex){check(x==0);}catch(NullPointerException ex){check(x!=0&&missing);}
      check(t.count()==before+(x==0||missing?0:1));
    }
    System.out.println("OK "+checks+" checks");
  }
}
