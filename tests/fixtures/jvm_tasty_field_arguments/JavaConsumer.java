import example.*;

public final class JavaConsumer {
  static int checks;
  static void check(boolean value) { checks++; if (!value) throw new AssertionError("check " + checks); }
  public static void main(String[] args) {
    Target t = new Target(); Reader r = new Reader(); Holder h = new Holder(t);
    Reader independent = new Reader(); Holder alias = new Holder(t);
    for (int style = 0; style < 2; style++) {
      for (int x : new int[]{Integer.MIN_VALUE,Integer.MAX_VALUE,-7,-1,0,1,3,7,32768,65536}) {
        if (style == 0) { r.setInt(x); r.setOther(3); } else { h.setInt(x); h.setOther(3); }
        int before = t.count();
        check((style == 0 ? r.pair(t) : h.pair()) == x - 3);
        check(t.left() == x); check(t.right() == 3); check(t.count() == before + 1);
        check((style == 0 ? r.immutable(t) : h.immutable()) == 19 - x);
        check(t.left() == 19); check(t.right() == x);
        if (style == 0) r.unit(t); else h.unit();
        check(t.left() == x); check(t.right() == 3);
        check((style == 0 ? r.mixed(t) : h.mixed()) == x);
        check(t.wideFirst() == 4294967297L);
        check((style == 0 ? r.add(3,t) : h.add(3)) == (x + 3) - 3);
        check((style == 0 ? r.subtract(3,t) : h.subtract(3)) == (x - 3) - 3);
        check((style == 0 ? r.multiply(3,t) : h.multiply(3)) == (x * 3) - 3);
        check((style == 0 ? r.divide(3,t) : h.divide(3)) == (x / 3) - 3);
        check((style == 0 ? r.remainder(3,t) : h.remainder(3)) == (x % 3) - 3);
        check((style == 0 ? r.nested(3,t) : h.nested(3)) == (x + 3) - 3);
        if (style == 0) { check(r.shadow(17,t) == 17 - x); check(t.left() == 17); check(t.right() == x); }
        before = t.count();
        try { if (style == 0) r.divide(0,t); else h.divide(0); throw new AssertionError(); }
        catch (ArithmeticException expected) { check(t.count() == before); }
        check((style == 0 ? independent.pair(t) : alias.pair()) == 4);
      }
      for (boolean x : new boolean[]{true,false}) {
        if (style == 0) r.setBoolean(x); else h.setBoolean(x);
        check((style == 0 ? r.readBoolean(t) : h.readBoolean()) == x); check(t.flagFirst() == x);
      }
      for (long x : new long[]{Long.MIN_VALUE,Long.MAX_VALUE,4294967297L,-1,0,1}) {
        if (style == 0) r.setLong(x); else h.setLong(x);
        check((style == 0 ? r.readLong(t) : h.readLong()) == x); check(t.wideFirst() == x);
      }
      for (int bits : new int[]{0,0x80000000,1,0x7f7fffff,0x7f800000,0x7fc12345}) {
        float x = Float.intBitsToFloat(bits); if (style == 0) r.setFloat(x); else h.setFloat(x);
        check(Float.floatToRawIntBits(style == 0 ? r.readFloat(t) : h.readFloat()) == bits);
        check(Float.floatToRawIntBits(t.smallFirst()) == bits);
      }
      for (long bits : new long[]{0,0x8000000000000000L,1,0x7fefffffffffffffL,0x7ff0000000000000L,0x7ff8123456789abcL}) {
        double x = Double.longBitsToDouble(bits); if (style == 0) r.setDouble(x); else h.setDouble(x);
        check(Double.doubleToRawLongBits(style == 0 ? r.readDouble(t) : h.readDouble()) == bits);
        check(Double.doubleToRawLongBits(t.largeFirst()) == bits);
      }
    }
    Holder empty = new Holder(null);
    try { r.divide(0,null); throw new AssertionError(); } catch (ArithmeticException expected) { check(true); }
    try { empty.divide(0); throw new AssertionError(); } catch (ArithmeticException expected) { check(true); }
    try { r.pair(null); throw new AssertionError(); } catch (NullPointerException expected) { check(true); }
    try { empty.pair(); throw new AssertionError(); } catch (NullPointerException expected) { check(true); }
    check(new Holder(new Target()).pair() == 4);
    System.out.println("OK " + checks + " checks");
  }
}
