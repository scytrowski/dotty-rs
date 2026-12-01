import example.*;
import java.util.function.*;

public class JavaConsumer {
    static int checks;
    static final Reader reader = new Reader();
    interface Call<R, A, B> { B run(R receiver, A left, B right); }
    interface Repeat<A> { A run(Target target, A value); }
    static void check(boolean value) {
        if (!value) throw new AssertionError("check " + checks);
        checks++;
    }
    static void equal(Object actual, Object expected) {
        // Boxed equals preserves signed zeros and treats all NaNs as equal.
        check(actual.equals(expected));
    }
    static void npe(Runnable call) {
        try { call.run(); throw new AssertionError("missing NPE"); }
        catch (NullPointerException expected) { checks++; }
    }
    static <A,B> void pair(A[] lefts, B[] rights, Call<Target,A,B> direct,
                          Call<Holder,A,B> field, Function<Target,A> leftValue,
                          Function<Target,B> rightValue) {
        for (A left : lefts) for (B right : rights) {
            Target target = new Target(), other = new Target();
            Holder holder = new Holder(target), alias = new Holder(target);
            equal(direct.run(target,left,right), right);
            equal(leftValue.apply(target), left); equal(rightValue.apply(target), right);
            check(target.observed() == 1);
            equal(field.run(holder,left,right), right);
            equal(leftValue.apply(target), left); equal(rightValue.apply(target), right);
            check(target.observed() == 2);
            equal(field.run(alias,left,right), right);
            equal(leftValue.apply(target), left); equal(rightValue.apply(target), right);
            check(target.observed() == 3); check(other.observed() == 0);
        }
        npe(() -> direct.run(null,lefts[0],rights[0]));
        npe(() -> field.run(new Holder(null),lefts[0],rights[0]));
    }
    static <A> void same(A[] values, Call<Target,A,A> middle, Call<Target,A,A> last,
                         Call<Target,A,A> swap, Repeat<A> repeat,
                         Call<Holder,A,A> wide, Call<Holder,A,A> parens,
                         Call<Holder,A,A> fieldRepeat,
                         Call<Target,A,A> store, Call<Holder,A,A> fieldStore,
                         Function<Target,A> leftValue, Function<Target,A> rightValue) {
        for (A left : values) for (A right : values) {
            Target target = new Target(); Holder holder = new Holder(target);
            equal(middle.run(target,left,right),right); check(target.observed()==1);
            equal(last.run(target,left,right),right); check(target.observed()==2);
            equal(swap.run(target,left,right),left); check(target.observed()==3);
            equal(leftValue.apply(target),right); equal(rightValue.apply(target),left);
            equal(repeat.run(target,left),left); check(target.observed()==4);
            equal(leftValue.apply(target),left); equal(rightValue.apply(target),left);
            equal(wide.run(holder,left,right),right); check(target.observed()==5);
            equal(parens.run(holder,left,right),right); check(target.observed()==6);
            equal(fieldRepeat.run(holder,left,right),left); check(target.observed()==7);
            equal(leftValue.apply(target),left); equal(rightValue.apply(target),left);
            store.run(target,left,right); check(target.observed()==8);
            equal(leftValue.apply(target),left); equal(rightValue.apply(target),right);
            fieldStore.run(holder,right,left); check(target.observed()==9);
            equal(leftValue.apply(target),right); equal(rightValue.apply(target),left);
        }
        npe(() -> store.run(null,values[0],values[0]));
        npe(() -> fieldStore.run(new Holder(null),values[0],values[0]));
    }
    public static void main(String[] args) {
        Integer[] ints = {Integer.MIN_VALUE,Integer.MAX_VALUE,1,-7};
        Boolean[] bools = {false,true};
        Long[] longs = {Long.MIN_VALUE,Long.MAX_VALUE,1L,0x100000001L};
        Float[] floats = {0.0f,-0.0f,Float.MIN_VALUE,Float.MAX_VALUE,
                          Float.POSITIVE_INFINITY,Float.NEGATIVE_INFINITY,Float.NaN};
        Double[] doubles = {0.0d,-0.0d,Double.MIN_VALUE,Double.MAX_VALUE,
                            Double.POSITIVE_INFINITY,Double.NEGATIVE_INFINITY,Double.NaN};
        pair(ints,ints, (t,l,r)->reader.pairII(t,l,r),
             (h,l,r)->h.pairII(l,r), Target::readLeftI, Target::readRightI);
        pair(ints,bools, (t,l,r)->reader.pairIB(t,l,r),
             (h,l,r)->h.pairIB(l,r), Target::readLeftI, Target::readRightB);
        pair(ints,longs, (t,l,r)->reader.pairIL(t,l,r),
             (h,l,r)->h.pairIL(l,r), Target::readLeftI, Target::readRightL);
        pair(ints,floats, (t,l,r)->reader.pairIF(t,l,r),
             (h,l,r)->h.pairIF(l,r), Target::readLeftI, Target::readRightF);
        pair(ints,doubles, (t,l,r)->reader.pairID(t,l,r),
             (h,l,r)->h.pairID(l,r), Target::readLeftI, Target::readRightD);
        pair(bools,ints, (t,l,r)->reader.pairBI(t,l,r),
             (h,l,r)->h.pairBI(l,r), Target::readLeftB, Target::readRightI);
        pair(bools,bools, (t,l,r)->reader.pairBB(t,l,r),
             (h,l,r)->h.pairBB(l,r), Target::readLeftB, Target::readRightB);
        pair(bools,longs, (t,l,r)->reader.pairBL(t,l,r),
             (h,l,r)->h.pairBL(l,r), Target::readLeftB, Target::readRightL);
        pair(bools,floats, (t,l,r)->reader.pairBF(t,l,r),
             (h,l,r)->h.pairBF(l,r), Target::readLeftB, Target::readRightF);
        pair(bools,doubles, (t,l,r)->reader.pairBD(t,l,r),
             (h,l,r)->h.pairBD(l,r), Target::readLeftB, Target::readRightD);
        pair(longs,ints, (t,l,r)->reader.pairLI(t,l,r),
             (h,l,r)->h.pairLI(l,r), Target::readLeftL, Target::readRightI);
        pair(longs,bools, (t,l,r)->reader.pairLB(t,l,r),
             (h,l,r)->h.pairLB(l,r), Target::readLeftL, Target::readRightB);
        pair(longs,longs, (t,l,r)->reader.pairLL(t,l,r),
             (h,l,r)->h.pairLL(l,r), Target::readLeftL, Target::readRightL);
        pair(longs,floats, (t,l,r)->reader.pairLF(t,l,r),
             (h,l,r)->h.pairLF(l,r), Target::readLeftL, Target::readRightF);
        pair(longs,doubles, (t,l,r)->reader.pairLD(t,l,r),
             (h,l,r)->h.pairLD(l,r), Target::readLeftL, Target::readRightD);
        pair(floats,ints, (t,l,r)->reader.pairFI(t,l,r),
             (h,l,r)->h.pairFI(l,r), Target::readLeftF, Target::readRightI);
        pair(floats,bools, (t,l,r)->reader.pairFB(t,l,r),
             (h,l,r)->h.pairFB(l,r), Target::readLeftF, Target::readRightB);
        pair(floats,longs, (t,l,r)->reader.pairFL(t,l,r),
             (h,l,r)->h.pairFL(l,r), Target::readLeftF, Target::readRightL);
        pair(floats,floats, (t,l,r)->reader.pairFF(t,l,r),
             (h,l,r)->h.pairFF(l,r), Target::readLeftF, Target::readRightF);
        pair(floats,doubles, (t,l,r)->reader.pairFD(t,l,r),
             (h,l,r)->h.pairFD(l,r), Target::readLeftF, Target::readRightD);
        pair(doubles,ints, (t,l,r)->reader.pairDI(t,l,r),
             (h,l,r)->h.pairDI(l,r), Target::readLeftD, Target::readRightI);
        pair(doubles,bools, (t,l,r)->reader.pairDB(t,l,r),
             (h,l,r)->h.pairDB(l,r), Target::readLeftD, Target::readRightB);
        pair(doubles,longs, (t,l,r)->reader.pairDL(t,l,r),
             (h,l,r)->h.pairDL(l,r), Target::readLeftD, Target::readRightL);
        pair(doubles,floats, (t,l,r)->reader.pairDF(t,l,r),
             (h,l,r)->h.pairDF(l,r), Target::readLeftD, Target::readRightF);
        pair(doubles,doubles, (t,l,r)->reader.pairDD(t,l,r),
             (h,l,r)->h.pairDD(l,r), Target::readLeftD, Target::readRightD);
        same(ints, (t,l,r)->reader.middleI(l,t,r), (t,l,r)->reader.lastI(l,r,t),
             (t,l,r)->reader.swapI(t,l,r), (t,v)->reader.repeatI(t,v),
             (h,l,r)->h.wideI(9000000000L,l,-0.0d,r,42), (h,l,r)->h.parenthesizedI(l,r),
             (h,l,r)->h.repeatI(l), (t,l,r)->{reader.storeI(t,l,r);return r;},
             (h,l,r)->{h.storeI(l,r);return r;}, Target::readLeftI, Target::readRightI);
        same(bools, (t,l,r)->reader.middleB(l,t,r), (t,l,r)->reader.lastB(l,r,t),
             (t,l,r)->reader.swapB(t,l,r), (t,v)->reader.repeatB(t,v),
             (h,l,r)->h.wideB(9000000000L,l,-0.0d,r,42), (h,l,r)->h.parenthesizedB(l,r),
             (h,l,r)->h.repeatB(l), (t,l,r)->{reader.storeB(t,l,r);return r;},
             (h,l,r)->{h.storeB(l,r);return r;}, Target::readLeftB, Target::readRightB);
        same(longs, (t,l,r)->reader.middleL(l,t,r), (t,l,r)->reader.lastL(l,r,t),
             (t,l,r)->reader.swapL(t,l,r), (t,v)->reader.repeatL(t,v),
             (h,l,r)->h.wideL(9000000000L,l,-0.0d,r,42), (h,l,r)->h.parenthesizedL(l,r),
             (h,l,r)->h.repeatL(l), (t,l,r)->{reader.storeL(t,l,r);return r;},
             (h,l,r)->{h.storeL(l,r);return r;}, Target::readLeftL, Target::readRightL);
        same(floats, (t,l,r)->reader.middleF(l,t,r), (t,l,r)->reader.lastF(l,r,t),
             (t,l,r)->reader.swapF(t,l,r), (t,v)->reader.repeatF(t,v),
             (h,l,r)->h.wideF(9000000000L,l,-0.0d,r,42), (h,l,r)->h.parenthesizedF(l,r),
             (h,l,r)->h.repeatF(l), (t,l,r)->{reader.storeF(t,l,r);return r;},
             (h,l,r)->{h.storeF(l,r);return r;}, Target::readLeftF, Target::readRightF);
        same(doubles, (t,l,r)->reader.middleD(l,t,r), (t,l,r)->reader.lastD(l,r,t),
             (t,l,r)->reader.swapD(t,l,r), (t,v)->reader.repeatD(t,v),
             (h,l,r)->h.wideD(9000000000L,l,-0.0d,r,42), (h,l,r)->h.parenthesizedD(l,r),
             (h,l,r)->h.repeatD(l), (t,l,r)->{reader.storeD(t,l,r);return r;},
             (h,l,r)->{h.storeD(l,r);return r;}, Target::readLeftD, Target::readRightD);
        System.out.println("OK " + checks + " checks");
    }
}
