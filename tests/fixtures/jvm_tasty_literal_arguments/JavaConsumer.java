import example.*;
import java.util.function.*;

public class JavaConsumer {
    static int checks;
    static final Reader reader = new Reader();
    static void check(boolean value) {
        if (!value) throw new AssertionError("check " + checks);
        checks++;
    }
    static void equal(Object actual, Object expected) { check(actual.equals(expected)); }
    static void npe(Runnable call) {
        try { call.run(); throw new AssertionError("missing NPE"); }
        catch (NullPointerException expected) { checks++; }
    }
    static <A> void literal(A value, Function<Target,A> ref, Function<Holder,A> field,
                            Function<Target,A> stored) {
        Target target = new Target(), other = new Target();
        Holder holder = new Holder(target), alias = new Holder(target);
        equal(ref.apply(target),value); equal(stored.apply(target),value); check(target.observed()==1);
        equal(field.apply(holder),value); equal(stored.apply(target),value); check(target.observed()==2);
        equal(field.apply(alias),value); equal(stored.apply(target),value); check(target.observed()==3);
        check(other.observed()==0);
        npe(()->ref.apply(null)); npe(()->field.apply(new Holder(null)));
    }
    static <A,B> void mixed(A literalLeft, B literalRight, A[] lefts, B[] rights,
                            BiFunction<A,Target,B> ref, BiFunction<Holder,B,B> field,
                            Function<Target,A> leftValue, Function<Target,B> rightValue) {
        for (A left : lefts) for (B right : rights) {
            Target target = new Target(), other = new Target();
            Holder holder = new Holder(target), alias = new Holder(target);
            equal(ref.apply(left,target),literalRight);
            equal(leftValue.apply(target),left); equal(rightValue.apply(target),literalRight);
            check(target.observed()==1);
            equal(field.apply(holder,right),right);
            equal(leftValue.apply(target),literalLeft); equal(rightValue.apply(target),right);
            check(target.observed()==2);
            equal(field.apply(alias,right),right);
            equal(leftValue.apply(target),literalLeft); equal(rightValue.apply(target),right);
            check(target.observed()==3); check(other.observed()==0);
        }
        npe(()->ref.apply(lefts[0],null)); npe(()->field.apply(new Holder(null),rights[0]));
    }
    static <A> void both(A left, A right, Function<Target,A> ref, Function<Holder,A> field,
                         Consumer<Target> store, Consumer<Holder> fieldStore,
                         Function<Target,A> leftValue, Function<Target,A> rightValue) {
        Target target = new Target(); Holder holder = new Holder(target);
        equal(ref.apply(target),left); equal(leftValue.apply(target),right);
        equal(rightValue.apply(target),left); check(target.observed()==1);
        equal(field.apply(holder),right); equal(leftValue.apply(target),left);
        equal(rightValue.apply(target),right); check(target.observed()==2);
        store.accept(target); equal(leftValue.apply(target),left);
        equal(rightValue.apply(target),right); check(target.observed()==3);
        fieldStore.accept(holder); equal(leftValue.apply(target),right);
        equal(rightValue.apply(target),left); check(target.observed()==4);
        npe(()->ref.apply(null)); npe(()->field.apply(new Holder(null)));
        npe(()->store.accept(null)); npe(()->fieldStore.accept(new Holder(null)));
    }
    public static void main(String[] args) {
        Integer[] ints = {Integer.MIN_VALUE,Integer.MAX_VALUE,1,-7};
        Boolean[] bools = {false,true};
        Long[] longs = {Long.MIN_VALUE,Long.MAX_VALUE,1L,0x100000001L};
        Float[] floats = {0.0f,-0.0f,Float.MIN_VALUE,Float.MAX_VALUE,
                          Float.POSITIVE_INFINITY,Float.NEGATIVE_INFINITY,Float.NaN};
        Double[] doubles = {0.0d,-0.0d,Double.MIN_VALUE,Double.MAX_VALUE,
                            Double.POSITIVE_INFINITY,Double.NEGATIVE_INFINITY,Double.NaN};
        literal(0, t->reader.lit0(t), Holder::lit0, Target::readRightI);
        literal(5, t->reader.lit1(t), Holder::lit1, Target::readRightI);
        literal(6, t->reader.lit2(t), Holder::lit2, Target::readRightI);
        literal(127, t->reader.lit3(t), Holder::lit3, Target::readRightI);
        literal(128, t->reader.lit4(t), Holder::lit4, Target::readRightI);
        literal(32767, t->reader.lit5(t), Holder::lit5, Target::readRightI);
        literal(32768, t->reader.lit6(t), Holder::lit6, Target::readRightI);
        literal(-2147483648, t->reader.lit7(t), Holder::lit7, Target::readRightI);
        literal(2147483647, t->reader.lit8(t), Holder::lit8, Target::readRightI);
        literal(-1, t->reader.lit9(t), Holder::lit9, Target::readRightI);
        literal(1_000, t->reader.lit10(t), Holder::lit10, Target::readRightI);
        literal(false, t->reader.lit11(t), Holder::lit11, Target::readRightB);
        literal(true, t->reader.lit12(t), Holder::lit12, Target::readRightB);
        literal(0L, t->reader.lit13(t), Holder::lit13, Target::readRightL);
        literal(1L, t->reader.lit14(t), Holder::lit14, Target::readRightL);
        literal(-9223372036854775808L, t->reader.lit15(t), Holder::lit15, Target::readRightL);
        literal(9223372036854775807L, t->reader.lit16(t), Holder::lit16, Target::readRightL);
        literal(4294967297L, t->reader.lit17(t), Holder::lit17, Target::readRightL);
        literal(0.0f, t->reader.lit18(t), Holder::lit18, Target::readRightF);
        literal(-0.0f, t->reader.lit19(t), Holder::lit19, Target::readRightF);
        literal(1.0f, t->reader.lit20(t), Holder::lit20, Target::readRightF);
        literal(2.0f, t->reader.lit21(t), Holder::lit21, Target::readRightF);
        literal(1.4e-45f, t->reader.lit22(t), Holder::lit22, Target::readRightF);
        literal(3.4028235e38f, t->reader.lit23(t), Holder::lit23, Target::readRightF);
        literal(0.0d, t->reader.lit24(t), Holder::lit24, Target::readRightD);
        literal(-0.0d, t->reader.lit25(t), Holder::lit25, Target::readRightD);
        literal(1.0d, t->reader.lit26(t), Holder::lit26, Target::readRightD);
        literal(4.9e-324, t->reader.lit27(t), Holder::lit27, Target::readRightD);
        literal(1.7976931348623157e308d, t->reader.lit28(t), Holder::lit28, Target::readRightD);
        mixed(32768,32768,ints,ints, (l,t)->reader.pairII(l,t),
              (h,r)->h.pairII(r), Target::readLeftI, Target::readRightI);
        mixed(32768,true,ints,bools, (l,t)->reader.pairIB(l,t),
              (h,r)->h.pairIB(r), Target::readLeftI, Target::readRightB);
        mixed(32768,4294967297L,ints,longs, (l,t)->reader.pairIL(l,t),
              (h,r)->h.pairIL(r), Target::readLeftI, Target::readRightL);
        mixed(32768,-0.0f,ints,floats, (l,t)->reader.pairIF(l,t),
              (h,r)->h.pairIF(r), Target::readLeftI, Target::readRightF);
        mixed(32768,4.9e-324,ints,doubles, (l,t)->reader.pairID(l,t),
              (h,r)->h.pairID(r), Target::readLeftI, Target::readRightD);
        mixed(true,32768,bools,ints, (l,t)->reader.pairBI(l,t),
              (h,r)->h.pairBI(r), Target::readLeftB, Target::readRightI);
        mixed(true,true,bools,bools, (l,t)->reader.pairBB(l,t),
              (h,r)->h.pairBB(r), Target::readLeftB, Target::readRightB);
        mixed(true,4294967297L,bools,longs, (l,t)->reader.pairBL(l,t),
              (h,r)->h.pairBL(r), Target::readLeftB, Target::readRightL);
        mixed(true,-0.0f,bools,floats, (l,t)->reader.pairBF(l,t),
              (h,r)->h.pairBF(r), Target::readLeftB, Target::readRightF);
        mixed(true,4.9e-324,bools,doubles, (l,t)->reader.pairBD(l,t),
              (h,r)->h.pairBD(r), Target::readLeftB, Target::readRightD);
        mixed(4294967297L,32768,longs,ints, (l,t)->reader.pairLI(l,t),
              (h,r)->h.pairLI(r), Target::readLeftL, Target::readRightI);
        mixed(4294967297L,true,longs,bools, (l,t)->reader.pairLB(l,t),
              (h,r)->h.pairLB(r), Target::readLeftL, Target::readRightB);
        mixed(4294967297L,4294967297L,longs,longs, (l,t)->reader.pairLL(l,t),
              (h,r)->h.pairLL(r), Target::readLeftL, Target::readRightL);
        mixed(4294967297L,-0.0f,longs,floats, (l,t)->reader.pairLF(l,t),
              (h,r)->h.pairLF(r), Target::readLeftL, Target::readRightF);
        mixed(4294967297L,4.9e-324,longs,doubles, (l,t)->reader.pairLD(l,t),
              (h,r)->h.pairLD(r), Target::readLeftL, Target::readRightD);
        mixed(-0.0f,32768,floats,ints, (l,t)->reader.pairFI(l,t),
              (h,r)->h.pairFI(r), Target::readLeftF, Target::readRightI);
        mixed(-0.0f,true,floats,bools, (l,t)->reader.pairFB(l,t),
              (h,r)->h.pairFB(r), Target::readLeftF, Target::readRightB);
        mixed(-0.0f,4294967297L,floats,longs, (l,t)->reader.pairFL(l,t),
              (h,r)->h.pairFL(r), Target::readLeftF, Target::readRightL);
        mixed(-0.0f,-0.0f,floats,floats, (l,t)->reader.pairFF(l,t),
              (h,r)->h.pairFF(r), Target::readLeftF, Target::readRightF);
        mixed(-0.0f,4.9e-324,floats,doubles, (l,t)->reader.pairFD(l,t),
              (h,r)->h.pairFD(r), Target::readLeftF, Target::readRightD);
        mixed(4.9e-324,32768,doubles,ints, (l,t)->reader.pairDI(l,t),
              (h,r)->h.pairDI(r), Target::readLeftD, Target::readRightI);
        mixed(4.9e-324,true,doubles,bools, (l,t)->reader.pairDB(l,t),
              (h,r)->h.pairDB(r), Target::readLeftD, Target::readRightB);
        mixed(4.9e-324,4294967297L,doubles,longs, (l,t)->reader.pairDL(l,t),
              (h,r)->h.pairDL(r), Target::readLeftD, Target::readRightL);
        mixed(4.9e-324,-0.0f,doubles,floats, (l,t)->reader.pairDF(l,t),
              (h,r)->h.pairDF(r), Target::readLeftD, Target::readRightF);
        mixed(4.9e-324,4.9e-324,doubles,doubles, (l,t)->reader.pairDD(l,t),
              (h,r)->h.pairDD(r), Target::readLeftD, Target::readRightD);
        both(-2147483648,32768, t->reader.bothI(t), Holder::bothI,
             t->reader.storeI(t), Holder::storeI, Target::readLeftI, Target::readRightI);
        both(false,true, t->reader.bothB(t), Holder::bothB,
             t->reader.storeB(t), Holder::storeB, Target::readLeftB, Target::readRightB);
        both(-9223372036854775808L,4294967297L, t->reader.bothL(t), Holder::bothL,
             t->reader.storeL(t), Holder::storeL, Target::readLeftL, Target::readRightL);
        both(-0.0f,1.4e-45f, t->reader.bothF(t), Holder::bothF,
             t->reader.storeF(t), Holder::storeF, Target::readLeftF, Target::readRightF);
        both(-0.0d,4.9e-324, t->reader.bothD(t), Holder::bothD,
             t->reader.storeD(t), Holder::storeD, Target::readLeftD, Target::readRightD);
        System.out.println("OK " + checks + " checks");
    }
}
