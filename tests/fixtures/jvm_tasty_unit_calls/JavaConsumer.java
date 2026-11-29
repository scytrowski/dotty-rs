import example.UnitCalls;
public class JavaConsumer {
  static int checks;
  static void check(boolean ok) { checks++; if (!ok) throw new AssertionError("check " + checks); }
  static class Recording extends UnitCalls {
    int calls, i; long l; boolean b; float f; double d;
    @Override public void sink(int i,long l,boolean b,float f,double d) {
      calls++; this.i=i; this.l=l; this.b=b; this.f=f; this.d=d; super.sink(i,l,b,f,d);
    }
    boolean recorded(int i,long l,boolean b,float f,double d) {
      return this.i==i && this.l==l && this.b==b && Float.floatToRawIntBits(this.f)==Float.floatToRawIntBits(f)
        && Double.doubleToRawLongBits(this.d)==Double.doubleToRawLongBits(d);
    }
  }
  public static void main(String[] args) {
    Recording p=new Recording();
    long[] ls={Long.MIN_VALUE,Long.MAX_VALUE,-9000000000L,9000000000L,-1,0,7};
    float[] fs={0f,-0f,Float.MIN_VALUE,Float.MAX_VALUE,Float.POSITIVE_INFINITY,Float.NEGATIVE_INFINITY,Float.intBitsToFloat(0x7fc01234)};
    double[] ds={0d,-0d,Double.MIN_VALUE,Double.MAX_VALUE,Double.POSITIVE_INFINITY,Double.NEGATIVE_INFINITY,Double.longBitsToDouble(0x7ff8000000001234L)};
    for(int n=0;n<ls.length;n++) {
      int i=n-3; long l=ls[n]; boolean b=n%2==0; float f=fs[n]; double d=ds[n]; int before=p.calls;
      p.reset(); p.forward(i,l,b,f,d); check(p.read()==6); check(p.calls==before+1); check(p.recorded(i,l,b,f,d));
      p.reset(); p.ordered(i,l,b,f,d); check(p.read()==123456); check(p.calls==before+2); check(p.recorded(i,l,b,f,d));
    }
    p.reset(); p.noarg(); check(p.read()==7);
    p.reset(); p.sequence(); check(p.read()==77);
    p.reset(); p.tail(); check(p.read()==7);
    p.reset(); check(p.statement()==42); check(p.read()==7);
    for(boolean b:new boolean[]{false,true}) {
      p.reset(); p.choose(b); check(p.read()==7);
      p.reset(); p.maybe(b); check(p.read()==(b?7:0));
      p.reset(); p.early(b); check(p.read()==(b?0:7));
      p.reset(); p.emptyIf(b); check(p.read()==0); p.emptyMaybe(b); check(p.read()==0);
    }
    for(int i:new int[]{0,1}) {p.reset();p.cases(i);check(p.read()==7);}
    for(int n:new int[]{0,1,3}) {
      int expected=n==0?0:n==1?7:777;
      p.reset();p.loop(n);check(p.read()==expected);p.reset();p.recur(n);check(p.read()==expected);
    }
    p.reset();p.returned();check(p.read()==7);p.reset();p.ascribed();check(p.read()==7);
    int before=p.calls;p.reset();
    try {p.exceptional(0);throw new AssertionError("exception lost");} catch(ArithmeticException expected){checks++;}
    check(p.read()==1234);check(p.calls==before);
    System.out.println("OK "+checks+" checks");
  }
}
