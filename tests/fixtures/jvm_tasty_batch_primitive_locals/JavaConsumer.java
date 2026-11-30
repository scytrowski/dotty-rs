public class JavaConsumer {
  static int checks;
  static void check(boolean value) {if (!value) throw new AssertionError("check " + checks); checks++;}
  public static void main(String[] args) {
    example.Factory factory = new example.Factory();
    for (int seed : new int[] {7, -2147483648, 2147483647}) {
      example.LocalI value = factory.makeI(seed);
      check(value.get() == seed);
      check(value.value(-11) == -11);
      check(value.literal() == 7);
      check(value.mutable(-11) == -11);
      check(value.run(-11,false) == -11);
      check(value.run(-11,true) == seed);
      check(value.nested(-11) == -11);
      check(value.shadow(-11) == seed);
      check(value.choose(-11,0) == -11);
      check(value.choose(-11,1) == seed);
      check(value.early(-11,true) == -11);
      check(value.early(-11,false) == seed);
      value.put(-11);
      check(value.get() == -11);
      value.discard(7);
      check(value.get() == -11);
    }
    for (boolean seed : new boolean[] {true, false, true}) {
      example.LocalB value = factory.makeB(seed);
      check(value.get() == seed);
      check(value.value(false) == false);
      check(value.literal() == true);
      check(value.mutable(false) == false);
      check(value.run(false,false) == false);
      check(value.run(false,true) == seed);
      check(value.nested(false) == false);
      check(value.shadow(false) == seed);
      check(value.choose(false,0) == false);
      check(value.choose(false,1) == seed);
      check(value.early(false,true) == false);
      check(value.early(false,false) == seed);
      value.put(false);
      check(value.get() == false);
      value.discard(true);
      check(value.get() == false);
    }
    for (long seed : new long[] {9000000000L, -9223372036854775808L, 9223372036854775807L}) {
      example.LocalL value = factory.makeL(seed);
      check(value.get() == seed);
      check(value.value(-17L) == -17L);
      check(value.literal() == 9000000000L);
      check(value.mutable(-17L) == -17L);
      check(value.run(-17L,false) == -17L);
      check(value.run(-17L,true) == seed);
      check(value.nested(-17L) == -17L);
      check(value.shadow(-17L) == seed);
      check(value.choose(-17L,0) == -17L);
      check(value.choose(-17L,1) == seed);
      check(value.early(-17L,true) == -17L);
      check(value.early(-17L,false) == seed);
      value.put(-17L);
      check(value.get() == -17L);
      value.discard(9000000000L);
      check(value.get() == -17L);
    }
    for (float seed : new float[] {-0.0f, java.lang.Float.NaN, java.lang.Float.POSITIVE_INFINITY}) {
      example.LocalF value = factory.makeF(seed);
      check(java.lang.Float.floatToRawIntBits(value.get()) == java.lang.Float.floatToRawIntBits(seed));
      check(java.lang.Float.floatToRawIntBits(value.value(1.25f)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.literal()) == java.lang.Float.floatToRawIntBits(-0.0f));
      check(java.lang.Float.floatToRawIntBits(value.mutable(1.25f)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.run(1.25f,false)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.run(1.25f,true)) == java.lang.Float.floatToRawIntBits(seed));
      check(java.lang.Float.floatToRawIntBits(value.nested(1.25f)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.shadow(1.25f)) == java.lang.Float.floatToRawIntBits(seed));
      check(java.lang.Float.floatToRawIntBits(value.choose(1.25f,0)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.choose(1.25f,1)) == java.lang.Float.floatToRawIntBits(seed));
      check(java.lang.Float.floatToRawIntBits(value.early(1.25f,true)) == java.lang.Float.floatToRawIntBits(1.25f));
      check(java.lang.Float.floatToRawIntBits(value.early(1.25f,false)) == java.lang.Float.floatToRawIntBits(seed));
      value.put(1.25f);
      check(java.lang.Float.floatToRawIntBits(value.get()) == java.lang.Float.floatToRawIntBits(1.25f));
      value.discard(-0.0f);
      check(java.lang.Float.floatToRawIntBits(value.get()) == java.lang.Float.floatToRawIntBits(1.25f));
    }
    for (double seed : new double[] {4.9e-324, -0.0d, java.lang.Double.NaN}) {
      example.LocalD value = factory.makeD(seed);
      check(java.lang.Double.doubleToRawLongBits(value.get()) == java.lang.Double.doubleToRawLongBits(seed));
      check(java.lang.Double.doubleToRawLongBits(value.value(-2.5d)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.literal()) == java.lang.Double.doubleToRawLongBits(4.9e-324));
      check(java.lang.Double.doubleToRawLongBits(value.mutable(-2.5d)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.run(-2.5d,false)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.run(-2.5d,true)) == java.lang.Double.doubleToRawLongBits(seed));
      check(java.lang.Double.doubleToRawLongBits(value.nested(-2.5d)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.shadow(-2.5d)) == java.lang.Double.doubleToRawLongBits(seed));
      check(java.lang.Double.doubleToRawLongBits(value.choose(-2.5d,0)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.choose(-2.5d,1)) == java.lang.Double.doubleToRawLongBits(seed));
      check(java.lang.Double.doubleToRawLongBits(value.early(-2.5d,true)) == java.lang.Double.doubleToRawLongBits(-2.5d));
      check(java.lang.Double.doubleToRawLongBits(value.early(-2.5d,false)) == java.lang.Double.doubleToRawLongBits(seed));
      value.put(-2.5d);
      check(java.lang.Double.doubleToRawLongBits(value.get()) == java.lang.Double.doubleToRawLongBits(-2.5d));
      value.discard(4.9e-324);
      check(java.lang.Double.doubleToRawLongBits(value.get()) == java.lang.Double.doubleToRawLongBits(-2.5d));
    }
    example.Mixed mixed = new example.Mixed();
    check(java.lang.Double.doubleToRawLongBits(mixed.run(7,true,9000000000L,1.25f,-0.0d)) == java.lang.Double.doubleToRawLongBits(-0.0d));
    check(java.lang.Double.doubleToRawLongBits(mixed.run(7,false,9000000000L,1.25f,-0.0d)) == java.lang.Double.doubleToRawLongBits(-0.0d));
    if (checks != 212) throw new AssertionError(checks);
    System.out.println("OK " + checks + " checks");
  }
}
