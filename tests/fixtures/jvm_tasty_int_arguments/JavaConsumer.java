import example.*;
import java.util.function.IntUnaryOperator;

public class JavaConsumer {
  static int checks;
  static void check(boolean value) {
    if (!value) throw new AssertionError("check " + checks);
    checks++;
  }
  static void throwsType(Class<? extends Throwable> expected, Runnable action) {
    try { action.run(); throw new AssertionError("missing " + expected); }
    catch (Throwable actual) { check(expected.isInstance(actual)); }
  }
  static void exercise(int x, boolean field) {
    Target t = new Target(); Target other = new Target();
    Holder h = new Holder(t); Reader r = new Reader();
    IntUnaryOperator[] actual = field
      ? new IntUnaryOperator[]{h::add,h::sub,h::mul,h::div,h::rem}
      : new IntUnaryOperator[]{v->r.add(v,t),v->r.sub(v,t),v->r.mul(v,t),v->r.div(v,t),v->r.rem(v,t)};
    int[] expected = {x+3,x-3,x*3,x/3,x%3};
    int calls=0;
    for (int i=0;i<actual.length;i++) {
      check(actual[i].applyAsInt(x)==expected[i]);
      check(t.left()==expected[i]); check(t.observed()==++calls);
    }
    check((field?h.nested(x):r.nested(x,t))==x/3);
    check(t.left()==(x+3)*(x-2)); check(t.right()==x/3); check(t.observed()==++calls);
    check((field?h.both(x):r.both(x,t))==x%3);
    check(t.left()==x/3); check(t.right()==x%3); check(t.observed()==++calls);
    check((field?h.ordered(x,7):r.ordered(x,7,t))==7-x);
    check(t.left()==x-7); check(t.right()==7-x); check(t.observed()==++calls);
    check((field?h.divideMinusOne(x):r.divideMinusOne(x,t))==x/-1);
    check(t.left()==x/-1); check(t.observed()==++calls);
    check((field?h.remainderMinusOne(x):r.remainderMinusOne(x,t))==0);
    check(t.left()==0); check(t.observed()==++calls);
    check((field?h.mixedLong(x):r.mixedLong(x,t))==Long.MIN_VALUE);
    check(t.longValue()==Long.MIN_VALUE); check(t.right()==(x+3)*(x-2)); check(t.observed()==++calls);
    check(Double.doubleToRawLongBits(field?h.mixedDouble(x):r.mixedDouble(x,t))==Long.MIN_VALUE);
    check(t.left()==(x+3)*(x-2)); check(Double.doubleToRawLongBits(t.doubleValue())==Long.MIN_VALUE); check(t.observed()==++calls);
    check(field?h.resultZ(x):r.resultZ(x,t)); check(t.left()==x+1); check(t.observed()==++calls);
    check((field?h.resultL(x):r.resultL(x,t))==4294967297L); check(t.left()==x+1); check(t.observed()==++calls);
    check(Float.floatToRawIntBits(field?h.resultF(x):r.resultF(x,t))==Integer.MIN_VALUE); check(t.left()==x+1); check(t.observed()==++calls);
    check(Double.doubleToRawLongBits(field?h.resultD(x):r.resultD(x,t))==1L); check(t.left()==x+1); check(t.observed()==++calls);
    if(field) h.resultV(x); else r.resultV(x,t);
    check(t.left()==x+1); check(t.observed()==++calls);
    if(field) { check(h.wideSlots(Long.MAX_VALUE,-0.0d,x)==x+3); check(t.left()==x+3); check(t.observed()==++calls); }
    throwsType(ArithmeticException.class,()->{if(field)h.divideZero(x);else r.divideZero(x,t);});
    throwsType(ArithmeticException.class,()->{if(field)h.remainderZero(x);else r.remainderZero(x,t);});
    check(t.observed()==calls); check(other.observed()==0);
    Holder alias=new Holder(t); check(alias.sub(x)==x-3); check(t.observed()==++calls);
    Holder nil=new Holder(null);
    throwsType(NullPointerException.class,()->{if(field)nil.add(x);else r.add(x,null);});
    // Arithmetic arguments are evaluated before invokevirtual tests the receiver.
    throwsType(ArithmeticException.class,()->{if(field)nil.divideZero(x);else r.divideZero(x,null);});
    throwsType(ArithmeticException.class,()->{if(field)nil.remainderZero(x);else r.remainderZero(x,null);});
    check(t.observed()==calls);
  }
  public static void main(String[] args) {
    int[] values={Integer.MIN_VALUE,Integer.MIN_VALUE+1,-32769,-128,-7,-3,-1,0,1,2,3,7,127,32768,Integer.MAX_VALUE-1,Integer.MAX_VALUE};
    for(int x:values) {exercise(x,false);exercise(x,true);}
    System.out.println("OK " + checks + " checks");
  }
}
