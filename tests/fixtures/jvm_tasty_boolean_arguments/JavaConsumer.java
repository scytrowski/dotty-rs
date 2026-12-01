import example.*;

public final class JavaConsumer {
  static int checks;
  static void check(boolean value) { checks++; if (!value) throw new AssertionError("check " + checks); }
  static boolean call(int m, int style, Reader r, Holder h, Target t, boolean a) {
    return switch (m) {
      case 0 -> style == 0 ? r.not(a,t) : h.not(a);
      case 1 -> style == 0 ? r.doubleNot(a,t) : h.doubleNot(a);
      case 2 -> style == 0 ? r.and(a,t) : h.and(a);
      case 3 -> style == 0 ? r.or(a,t) : h.or(a);
      case 4 -> style == 0 ? r.xor(a,t) : h.xor(a);
      case 5 -> style == 0 ? r.notAnd(a,t) : h.notAnd(a);
      case 6 -> style == 0 ? r.nested(a,t) : h.nested(a);
      case 7 -> style == 0 ? r.andTrue(a,t) : h.andTrue(a);
      case 8 -> style == 0 ? r.falseOr(a,t) : h.falseOr(a);
      case 9 -> style == 0 ? r.notField(a,t) : h.notField(a);
      default -> throw new AssertionError();
    };
  }
  public static void main(String[] args) {
    boolean[][] truth = {{true,false,true,false},{false,true,false,true},{false,false,false,true},
      {false,true,true,true},{false,true,true,false},{true,true,true,false},{true,true,true,true},
      {false,true,false,true},{false,true,false,true},{true,true,false,false}};
    Target t = new Target(); Reader r = new Reader(); Holder h = new Holder(t);
    Reader independent = new Reader(); Holder alias = new Holder(t);
    for (int style = 0; style < 2; style++) for (boolean flag : new boolean[]{false,true})
      for (boolean a : new boolean[]{false,true}) for (boolean other : new boolean[]{false,true}) {
        if (style == 0) { r.setFlag(flag); r.setOther(other); } else { h.setFlag(flag); h.setOther(other); }
        int column = (flag ? 2 : 0) + (a ? 1 : 0);
        for (int m = 0; m < 10; m++) {
          int before = t.count(); boolean expected = truth[m][column];
          check(call(m,style,r,h,t,a) == (expected != other));
          check(t.left() == expected); check(t.right() == other); check(t.count() == before + 1);
        }
        int before = t.count();
        check((style == 0 ? r.second(a,t) : h.second(a)) == (flag != !a));
        check(t.left() == flag); check(t.right() == !a); check(t.count() == before + 1);
        before = t.count();
        check((style == 0 ? r.wide(a,t) : h.wide(a)) == truth[5][column]);
        check(t.left() == truth[5][column]); check(t.wideSeen() == 4294967297L); check(t.count() == before + 1);
        before = t.count();
        check((style == 0 ? r.tail(a,t) : h.tail(a)) == !a);
        check(t.left() == !a); check(Double.doubleToRawLongBits(t.tailSeen()) == 0x8000000000000000L); check(t.count() == before + 1);
        before = t.count(); if (style == 0) r.unit(a,t); else h.unit(a);
        check(t.left() == !a); check(t.right() == truth[3][column]); check(t.count() == before + 1);
        before = t.count(); check((style == 0 ? r.resultInt(a,t) : h.resultInt(a)) == 7);
        check(t.left() == !a); check(t.count() == before + 1);
        before = t.count(); check((style == 0 ? r.resultLong(a,t) : h.resultLong(a)) == 4294967297L);
        check(t.left() == !a); check(t.count() == before + 1);
        before = t.count(); check(Float.floatToRawIntBits(style == 0 ? r.resultFloat(a,t) : h.resultFloat(a)) == 0x80000000);
        check(t.left() == !a); check(t.count() == before + 1);
        before = t.count(); check(Double.doubleToRawLongBits(style == 0 ? r.resultDouble(a,t) : h.resultDouble(a)) == 0x8000000000000000L);
        check(t.left() == !a); check(t.count() == before + 1);
        for (boolean b : new boolean[]{false,true}) {
          before = t.count(); check((style == 0 ? r.both(a,b,t) : h.both(a,b)) == (!a != (b != flag)));
          check(t.left() == !a); check(t.right() == (b != flag)); check(t.count() == before + 1);
          if (style == 0) {
            before = t.count(); check(r.middle(a,t,b) == (!a != (b != flag)));
            check(t.left() == !a); check(t.right() == (b != flag)); check(t.count() == before + 1);
          }
        }
        before = t.count(); check((style == 0 ? r.shadow(a,t) : h.shadow(a)) == (!a != !flag));
        check(t.left() == !a); check(t.right() == !flag); check(t.count() == before + 1);
        before = t.count(); check((style == 0 ? r.fields(t) : h.fields()) == flag);
        check(t.left() == !flag); check(t.right()); check(t.count() == before + 1);
        before = t.count(); check(style == 0 ? independent.fields(t) : alias.fields());
        check(!t.left()); check(t.right()); check(t.count() == before + 1);
      }
    int before = t.count(); Holder empty = new Holder(null);
    try { r.not(false,null); throw new AssertionError(); } catch (NullPointerException expected) { check(true); }
    check(t.count() == before);
    try { empty.nested(true); throw new AssertionError(); } catch (NullPointerException expected) { check(true); }
    check(t.count() == before);
    Target separate = new Target(); check(new Holder(separate).fields()); check(separate.count() == 1); check(t.count() == before);
    System.out.println("OK " + checks + " checks");
  }
}
