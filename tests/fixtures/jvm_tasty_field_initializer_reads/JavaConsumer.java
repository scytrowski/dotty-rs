import example.FieldInitializerReads;
import java.lang.reflect.Modifier;
public class JavaConsumer {
  static int checks;
  static void check(boolean ok){checks++;if(!ok)throw new AssertionError("check "+checks);}
  static boolean eq(float a,float b){return Float.floatToRawIntBits(a)==Float.floatToRawIntBits(b);}
  static boolean eq(double a,double b){return Double.doubleToRawLongBits(a)==Double.doubleToRawLongBits(b);}
  public static void main(String[] args) throws Exception {
    for(int seed:new int[]{Integer.MIN_VALUE,Integer.MAX_VALUE,-9,0,1,7,999}) {
      FieldInitializerReads p=new FieldInitializerReads(seed),other=new FieldInitializerReads(seed+1);
      check(p.getSeedI()==seed);check(p.getCurrentI()==seed);check(p.getSnapshotI()==seed);check(p.getMirrorI()==seed);check(p.getFinalI()==seed);
      int[] valuesI=new int[]{Integer.MIN_VALUE,Integer.MAX_VALUE,-9,0,999};
      for(int round=0;round<valuesI.length;round++) {
        int x=valuesI[round],y=valuesI[(round+1)%valuesI.length],old=round==0?seed:valuesI[round];
        p.setI(x);
        check(p.getCurrentI()==x);check(p.getMirrorI()==old);check(p.getSeedI()==seed);check(p.getSnapshotI()==seed);check(p.getFinalI()==seed);
        p.setMirrorI(y);
        check(p.getCurrentI()==x);check(p.getMirrorI()==y);check(p.getSnapshotI()==seed);check(p.getFinalI()==seed);check(other.getCurrentI()==seed+1);check(other.getMirrorI()==seed+1);
      }
      check(p.getSeedB()==true);check(p.getCurrentB()==true);check(p.getSnapshotB()==true);check(p.getMirrorB()==true);check(p.getFinalB()==true);
      boolean[] valuesB=new boolean[]{false,true,false,true,false};
      for(int round=0;round<valuesB.length;round++) {
        boolean x=valuesB[round],y=valuesB[(round+1)%valuesB.length],old=round==0?true:valuesB[round];
        p.setB(x);
        check(p.getCurrentB()==x);check(p.getMirrorB()==old);check(p.getSeedB()==true);check(p.getSnapshotB()==true);check(p.getFinalB()==true);
        p.setMirrorB(y);
        check(p.getCurrentB()==x);check(p.getMirrorB()==y);check(p.getSnapshotB()==true);check(p.getFinalB()==true);check(other.getCurrentB()==true);check(other.getMirrorB()==true);
      }
      check(p.getSeedL()==Long.MIN_VALUE);check(p.getCurrentL()==Long.MIN_VALUE);check(p.getSnapshotL()==Long.MIN_VALUE);check(p.getMirrorL()==Long.MIN_VALUE);check(p.getFinalL()==Long.MIN_VALUE);
      long[] valuesL=new long[]{Long.MAX_VALUE,-9L,0L,1L,Long.MIN_VALUE};
      for(int round=0;round<valuesL.length;round++) {
        long x=valuesL[round],y=valuesL[(round+1)%valuesL.length],old=round==0?Long.MIN_VALUE:valuesL[round];
        p.setL(x);
        check(p.getCurrentL()==x);check(p.getMirrorL()==old);check(p.getSeedL()==Long.MIN_VALUE);check(p.getSnapshotL()==Long.MIN_VALUE);check(p.getFinalL()==Long.MIN_VALUE);
        p.setMirrorL(y);
        check(p.getCurrentL()==x);check(p.getMirrorL()==y);check(p.getSnapshotL()==Long.MIN_VALUE);check(p.getFinalL()==Long.MIN_VALUE);check(other.getCurrentL()==Long.MIN_VALUE);check(other.getMirrorL()==Long.MIN_VALUE);
      }
      check(eq(p.getSeedF(),-0.0f));check(eq(p.getCurrentF(),-0.0f));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getMirrorF(),-0.0f));check(eq(p.getFinalF(),-0.0f));
      float[] valuesF=new float[]{Float.MIN_VALUE,1.5f,0.0f,-0.0f,Float.MAX_VALUE};
      for(int round=0;round<valuesF.length;round++) {
        float x=valuesF[round],y=valuesF[(round+1)%valuesF.length],old=round==0?-0.0f:valuesF[round];
        p.setF(x);
        check(eq(p.getCurrentF(),x));check(eq(p.getMirrorF(),old));check(eq(p.getSeedF(),-0.0f));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getFinalF(),-0.0f));
        p.setMirrorF(y);
        check(eq(p.getCurrentF(),x));check(eq(p.getMirrorF(),y));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getFinalF(),-0.0f));check(eq(other.getCurrentF(),-0.0f));check(eq(other.getMirrorF(),-0.0f));
      }
      check(eq(p.getSeedD(),Double.MIN_VALUE));check(eq(p.getCurrentD(),Double.MIN_VALUE));check(eq(p.getSnapshotD(),Double.MIN_VALUE));check(eq(p.getMirrorD(),Double.MIN_VALUE));check(eq(p.getFinalD(),Double.MIN_VALUE));
      double[] valuesD=new double[]{-0.0d,0.0d,Double.MAX_VALUE,2.5d,Double.MIN_VALUE};
      for(int round=0;round<valuesD.length;round++) {
        double x=valuesD[round],y=valuesD[(round+1)%valuesD.length],old=round==0?Double.MIN_VALUE:valuesD[round];
        p.setD(x);
        check(eq(p.getCurrentD(),x));check(eq(p.getMirrorD(),old));check(eq(p.getSeedD(),Double.MIN_VALUE));check(eq(p.getSnapshotD(),Double.MIN_VALUE));check(eq(p.getFinalD(),Double.MIN_VALUE));
        p.setMirrorD(y);
        check(eq(p.getCurrentD(),x));check(eq(p.getMirrorD(),y));check(eq(p.getSnapshotD(),Double.MIN_VALUE));check(eq(p.getFinalD(),Double.MIN_VALUE));check(eq(other.getCurrentD(),Double.MIN_VALUE));check(eq(other.getMirrorD(),Double.MIN_VALUE));
      }
    }
    String[] names={"seedI","currentI","snapshotI","mirrorI","finalI","seedB","currentB","snapshotB","mirrorB","finalB","seedL","currentL","snapshotL","mirrorL","finalL","seedF","currentF","snapshotF","mirrorF","finalF","seedD","currentD","snapshotD","mirrorD","finalD"};
    Class<?>[] types={int.class,int.class,int.class,int.class,int.class,boolean.class,boolean.class,boolean.class,boolean.class,boolean.class,long.class,long.class,long.class,long.class,long.class,float.class,float.class,float.class,float.class,float.class,double.class,double.class,double.class,double.class,double.class};
    for(int i=0;i<names.length;i++) {
      var field=FieldInitializerReads.class.getDeclaredField(names[i]);check(Modifier.isPrivate(field.getModifiers()) && Modifier.isFinal(field.getModifiers())==(i%5==0 || i%5==2 || i%5==4));check(field.getType()==types[i]);
    }
    check(FieldInitializerReads.class.getDeclaredFields().length==names.length);
    System.out.println("OK "+checks+" checks");
  }
}
