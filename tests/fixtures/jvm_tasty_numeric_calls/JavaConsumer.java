import example.NumericCalls;
public class JavaConsumer {
    static int checks;
    static void check(boolean ok) { checks++; if (!ok) throw new AssertionError("check " + checks); }
    static boolean eq(float a, float b) { return Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b) || Float.isNaN(a)&&Float.isNaN(b); }
    static boolean eq(double a, double b) { return Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b) || Double.isNaN(a)&&Double.isNaN(b); }
    public static void main(String[] args) { NumericCalls p = new NumericCalls();
        for (long x : new long[]{Long.MIN_VALUE, Long.MAX_VALUE, -9000000000L, 9000000000L, -1L, 0L, 7L}) {
            check(p.idL(x) == x);
            check(p.explicitL(x) == x);
            check(p.nestedL(x) == x);
            check(p.localL(x) == x);
            check(p.assignL(x) == x);
            check(p.returnedL(x) == x);
            check(p.ascribedL(x) == x);
            check(p.loopL(x) == x);
            check(p.chooseL(true,x) == x);
            check(p.argumentL(true,x) == x);
            check(p.chooseL(false,x) == 7L);
            check(p.argumentL(false,x) == 7L);
            check(p.matchedL(0,x) == x);
            check(p.matchArgL(0,x) == x);
            check(p.guardedL(0,x) == x);
            check(p.matchedL(1,x) == 7L);
            check(p.matchArgL(1,x) == 7L);
            check(p.guardedL(1,x) == 7L);
            check(p.orderedL(x,7L) == 7L);
            check(p.onceL(x,7L) == 7L);
            check(p.noargCallL() == 7L);
            p.discardL(x); check(p.callIntL(x) == 2);
            check(!p.skippedL(x,0));
            try { p.exceptionalL(x,0); throw new AssertionError("exception lost"); } catch (ArithmeticException expected) {checks++;}
        }
        for (float x : new float[]{0.0f, -0.0f, Float.MIN_VALUE, Float.MAX_VALUE, Float.POSITIVE_INFINITY, Float.NEGATIVE_INFINITY, Float.intBitsToFloat(0x7fc01234)}) {
            check(eq(p.idF(x),x));
            check(eq(p.explicitF(x),x));
            check(eq(p.nestedF(x),x));
            check(eq(p.localF(x),x));
            check(eq(p.assignF(x),x));
            check(eq(p.returnedF(x),x));
            check(eq(p.ascribedF(x),x));
            check(eq(p.loopF(x),x));
            check(eq(p.chooseF(true,x),x));
            check(eq(p.argumentF(true,x),x));
            check(eq(p.chooseF(false,x),1.5f));
            check(eq(p.argumentF(false,x),1.5f));
            check(eq(p.matchedF(0,x),x));
            check(eq(p.matchArgF(0,x),x));
            check(eq(p.guardedF(0,x),x));
            check(eq(p.matchedF(1,x),1.5f));
            check(eq(p.matchArgF(1,x),1.5f));
            check(eq(p.guardedF(1,x),1.5f));
            check(eq(p.orderedF(x,1.5f),1.5f));
            check(eq(p.onceF(x,1.5f),1.5f));
            check(eq(p.noargCallF(),1.5f));
            p.discardF(x); check(p.callIntF(x) == 2);
            check(!p.skippedF(x,0));
            try { p.exceptionalF(x,0); throw new AssertionError("exception lost"); } catch (ArithmeticException expected) {checks++;}
        }
        for (double x : new double[]{0.0d, -0.0d, Double.MIN_VALUE, Double.MAX_VALUE, Double.POSITIVE_INFINITY, Double.NEGATIVE_INFINITY, Double.longBitsToDouble(0x7ff8000000001234L)}) {
            check(eq(p.idD(x),x));
            check(eq(p.explicitD(x),x));
            check(eq(p.nestedD(x),x));
            check(eq(p.localD(x),x));
            check(eq(p.assignD(x),x));
            check(eq(p.returnedD(x),x));
            check(eq(p.ascribedD(x),x));
            check(eq(p.loopD(x),x));
            check(eq(p.chooseD(true,x),x));
            check(eq(p.argumentD(true,x),x));
            check(eq(p.chooseD(false,x),1.5d));
            check(eq(p.argumentD(false,x),1.5d));
            check(eq(p.matchedD(0,x),x));
            check(eq(p.matchArgD(0,x),x));
            check(eq(p.guardedD(0,x),x));
            check(eq(p.matchedD(1,x),1.5d));
            check(eq(p.matchArgD(1,x),1.5d));
            check(eq(p.guardedD(1,x),1.5d));
            check(eq(p.orderedD(x,1.5d),1.5d));
            check(eq(p.onceD(x,1.5d),1.5d));
            check(eq(p.noargCallD(),1.5d));
            p.discardD(x); check(p.callIntD(x) == 2);
            check(!p.skippedD(x,0));
            try { p.exceptionalD(x,0); throw new AssertionError("exception lost"); } catch (ArithmeticException expected) {checks++;}
        }
        check(eq(p.mixedCall(4,Long.MIN_VALUE,true,-0.0f,-0.0d,Long.MAX_VALUE),-0.0d));
        check(p.calleeEffects(1L, -0.0f, -0.0d) == 3);
        check(!p.skippedNumeric(2L)); check(p.read() == 3);
        try { p.earlyFailure(0); throw new AssertionError("exception lost"); } catch (ArithmeticException expected) { checks++; }
        check(p.read() == 0);
        System.out.println("OK " + checks + " checks");
}}
