import example.PrimitiveVals;
import java.lang.reflect.Modifier;
public class JavaConsumer {
  static int checks;
  static void check(boolean ok){checks++;if(!ok)throw new AssertionError("check "+checks);}
  static boolean eq(float a,float b){return Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean eq(double a,double b){return Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  public static void main(String[] args) throws Exception {
    for(int seed:new int[]{Integer.MIN_VALUE,Integer.MAX_VALUE,-9,0,1,7,999}) {
      PrimitiveVals p=new PrimitiveVals(seed),other=new PrimitiveVals(seed+1);
      check(p.getSeed()==seed);check(p.explicitSeed()==seed);check(p.seedWhenEnabled()==seed);
      check(p.getB());check(p.explicitB());check(p.getL()==9000000000L);check(p.explicitL()==9000000000L);
      check(p.getMin()==Long.MIN_VALUE);check(p.getMax()==Long.MAX_VALUE);
      check(eq(p.getF(),-0.0f));check(eq(p.explicitF(),-0.0f));check(eq(p.getD(),Double.MIN_VALUE));check(eq(p.explicitD(),Double.MIN_VALUE));
      check(p.chooseI(true,42)==seed);check(p.chooseI(false,42)==42);check(p.chooseB(true,false));check(!p.chooseB(false,false));
      check(p.chooseL(true,-9L)==9000000000L);check(p.chooseL(false,-9L)==-9L);
      check(eq(p.chooseF(true,1.5f),-0.0f));check(eq(p.chooseF(false,1.5f),1.5f));
      check(eq(p.chooseD(true,2.5d),Double.MIN_VALUE));check(eq(p.chooseD(false,2.5d),2.5d));
      check(eq(p.matched(0,2.5d),Double.MIN_VALUE));check(eq(p.matched(1,2.5d),2.5d));
      check(p.shadow(Long.MIN_VALUE+seed)==Long.MIN_VALUE+seed);check(p.local()==17L);check(p.explicitL()==9000000000L);
      check(eq(p.throughCall(),Double.MIN_VALUE));check(eq(p.returned(),Double.MIN_VALUE));check(p.discarded()==7);
      check(p.getScratch()==0L);check(p.getCopies()==0);p.setScratch(-9L);check(p.getScratch()==-9L);check(p.getL()==9000000000L);
      p.copy();check(p.getScratch()==9000000000L);check(p.getCopies()==1);p.reset();p.copyLoop(0);check(p.getScratch()==0L);check(p.getCopies()==0);
      p.copyLoop(3);check(p.getScratch()==9000000000L);check(p.getCopies()==3);check(other.getSeed()==seed+1);check(other.getScratch()==0L);check(other.getCopies()==0);
    }
    String[] names={"seed","flag","whole","low","high","ratio","precise","scratch","copies"};
    Class<?>[] types={int.class,boolean.class,long.class,long.class,long.class,float.class,double.class,long.class,int.class};
    for(int i=0;i<names.length;i++) {
      var field=PrimitiveVals.class.getDeclaredField(names[i]);check(Modifier.isPrivate(field.getModifiers()) && Modifier.isFinal(field.getModifiers())==(i<7));check(field.getType()==types[i]);
    }
    check(PrimitiveVals.class.getDeclaredFields().length==names.length);
    System.out.println("OK "+checks+" checks");
  }
}
