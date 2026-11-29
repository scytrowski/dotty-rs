import example.NumericFields;
public class JavaConsumer {
  static int checks;
  static void check(boolean ok) {checks++;if(!ok)throw new AssertionError("check "+checks);}
  static boolean eq(float a,float b){return Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean eq(double a,double b){return Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  static void state(NumericFields p,long l,float f,double d){check(p.getL()==l);check(eq(p.getF(),f));check(eq(p.getD(),d));}
  public static void main(String[] args) {
    NumericFields p=new NumericFields(),other=new NumericFields();state(p,9000000000L,-0.0f,Double.MIN_VALUE);
    check(p.getCopied()==Long.MIN_VALUE);check(p.isEnabled());check(p.trace()==0);
    long[] ls={Long.MIN_VALUE,Long.MAX_VALUE,-9000000000L,9000000000L,-1L,0L,7L};
    float[] fs={0f,-0f,Float.MIN_VALUE,Float.MAX_VALUE,Float.POSITIVE_INFINITY,Float.NEGATIVE_INFINITY,Float.intBitsToFloat(0x7fc01234)};
    double[] ds={0d,-0d,Double.MIN_VALUE,Double.MAX_VALUE,Double.POSITIVE_INFINITY,Double.NEGATIVE_INFINITY,Double.longBitsToDouble(0x7ff8000000001234L)};
    for(int n=0;n<ls.length;n++) {
      long l=ls[n];float f=fs[n];double d=ds[n];
      p.setL(l);p.setF(f);p.setD(d);state(p,l,f,d);
      check(p.explicitL()==l);check(eq(p.explicitF(),f));check(eq(p.explicitD(),d));
      check(p.chooseL(true,37L)==l);check(eq(p.chooseF(true,1.5f),f));check(eq(p.chooseD(true,2.5d),d));
      check(p.chooseL(false,37L)==37L);check(eq(p.chooseF(false,1.5f),1.5f));check(eq(p.chooseD(false,2.5d),2.5d));
      p.chooseSet(false,37L,1.5f,2.5d);state(p,l,f,d);
      p.chooseSet(true,37L,1.5f,2.5d);state(p,37L,1.5f,2.5d);p.setAll(l,f,d);
      check(eq(p.matched(0,2.5d),d));check(eq(p.matched(1,2.5d),2.5d));
      p.matchSet(0,f,1.5f);check(eq(p.getF(),f));p.matchSet(1,f,1.5f);check(eq(p.getF(),1.5f));p.setF(f);
      p.resetTrace();p.loop(0,l,f,d);state(p,l,f,d);check(p.trace()==0);
      p.loop(3,l,f,d);state(p,l,f,d);check(p.trace()==3);
      check(p.shadow()==17L);check(p.getL()==l);check(p.copy()==l);check(p.getCopied()==l);
      check(eq(p.throughCall(),d));check(eq(p.returned(),d));check(p.discarded()==7);
      p.resetTrace();p.ordered(l,f,d);state(p,l,f,d);check(p.trace()==123);check(p.isEnabled());
    }
    state(other,9000000000L,-0.0f,Double.MIN_VALUE);
    p.toggle(false);check(!p.isEnabled());p.toggle(true);check(p.isEnabled());
    p.setAll(3L,1.5f,2.5d);p.resetTrace();
    try{p.exceptional(101L,0,-9d);throw new AssertionError("exception lost");}catch(ArithmeticException expected){checks++;}
    state(p,101L,1.5f,2.5d);check(p.trace()==1);
    System.out.println("OK "+checks+" checks");
  }
}
