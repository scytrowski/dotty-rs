import example.*;
import java.lang.reflect.Modifier;
public class JavaConsumer {
 static int checks;
 static void check(boolean ok){checks++;if(!ok)throw new AssertionError("check "+checks);}
 static boolean eq(float a,float b){return Float.isNaN(a)&&Float.isNaN(b)||Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
 static boolean eq(double a,double b){return Double.isNaN(a)&&Double.isNaN(b)||Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
 public static void main(String[] args) throws Exception {
  Factory factory=new Factory();
  int[] valuesI=new int[]{Integer.MIN_VALUE,-1,0,1,999,Integer.MAX_VALUE};
  for(int i=0;i<valuesI.length;i++) {
   int seed=valuesI[i],x=valuesI[(i+1)%valuesI.length],y=valuesI[(i+2)%valuesI.length];
   BoxI p=new BoxI(seed),other=factory.makeI(seed);
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x);
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(String name:new String[]{"initial","current","snapshot","mirror"}) {
   var f=BoxI.class.getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name.equals("initial")||name.equals("snapshot")));check(f.getType()==int.class);
  }
  check(BoxI.class.getDeclaredFields().length==4);
  check(BoxI.class.getConstructor(int.class).getParameterTypes().length==1);
  check(Factory.class.getMethod("makeI",int.class).getReturnType()==BoxI.class);
  boolean[] valuesB=new boolean[]{false,true};
  for(int i=0;i<valuesB.length;i++) {
   boolean seed=valuesB[i],x=valuesB[(i+1)%valuesB.length],y=valuesB[(i+2)%valuesB.length];
   BoxB p=new BoxB(seed),other=factory.makeB(seed);
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x);
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(String name:new String[]{"initial","current","snapshot","mirror"}) {
   var f=BoxB.class.getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name.equals("initial")||name.equals("snapshot")));check(f.getType()==boolean.class);
  }
  check(BoxB.class.getDeclaredFields().length==4);
  check(BoxB.class.getConstructor(boolean.class).getParameterTypes().length==1);
  check(Factory.class.getMethod("makeB",boolean.class).getReturnType()==BoxB.class);
  long[] valuesL=new long[]{Long.MIN_VALUE,-9000000000L,-1L,0L,1L,9000000000L,Long.MAX_VALUE};
  for(int i=0;i<valuesL.length;i++) {
   long seed=valuesL[i],x=valuesL[(i+1)%valuesL.length],y=valuesL[(i+2)%valuesL.length];
   BoxL p=new BoxL(seed),other=factory.makeL(seed);
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x);
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(String name:new String[]{"initial","current","snapshot","mirror"}) {
   var f=BoxL.class.getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name.equals("initial")||name.equals("snapshot")));check(f.getType()==long.class);
  }
  check(BoxL.class.getDeclaredFields().length==4);
  check(BoxL.class.getConstructor(long.class).getParameterTypes().length==1);
  check(Factory.class.getMethod("makeL",long.class).getReturnType()==BoxL.class);
  float[] valuesF=new float[]{-Float.MAX_VALUE,-1.5f,-0.0f,0.0f,Float.MIN_VALUE,1.5f,Float.MAX_VALUE,Float.NEGATIVE_INFINITY,Float.POSITIVE_INFINITY,Float.NaN};
  for(int i=0;i<valuesF.length;i++) {
   float seed=valuesF[i],x=valuesF[(i+1)%valuesF.length],y=valuesF[(i+2)%valuesF.length];
   BoxF p=new BoxF(seed),other=factory.makeF(seed);
   check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),seed));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   check(eq(p.echo(x),x));
   p.setCurrent(x);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   p.setMirror(y);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),y));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
  }
  for(String name:new String[]{"initial","current","snapshot","mirror"}) {
   var f=BoxF.class.getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name.equals("initial")||name.equals("snapshot")));check(f.getType()==float.class);
  }
  check(BoxF.class.getDeclaredFields().length==4);
  check(BoxF.class.getConstructor(float.class).getParameterTypes().length==1);
  check(Factory.class.getMethod("makeF",float.class).getReturnType()==BoxF.class);
  double[] valuesD=new double[]{-Double.MAX_VALUE,-1.5d,-0.0d,0.0d,Double.MIN_VALUE,1.5d,Double.MAX_VALUE,Double.NEGATIVE_INFINITY,Double.POSITIVE_INFINITY,Double.NaN};
  for(int i=0;i<valuesD.length;i++) {
   double seed=valuesD[i],x=valuesD[(i+1)%valuesD.length],y=valuesD[(i+2)%valuesD.length];
   BoxD p=new BoxD(seed),other=factory.makeD(seed);
   check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),seed));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   check(eq(p.echo(x),x));
   p.setCurrent(x);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   p.setMirror(y);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),y));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
  }
  for(String name:new String[]{"initial","current","snapshot","mirror"}) {
   var f=BoxD.class.getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name.equals("initial")||name.equals("snapshot")));check(f.getType()==double.class);
  }
  check(BoxD.class.getDeclaredFields().length==4);
  check(BoxD.class.getConstructor(double.class).getParameterTypes().length==1);
  check(Factory.class.getMethod("makeD",double.class).getReturnType()==BoxD.class);
  System.out.println("OK "+checks+" checks");
 }
}
