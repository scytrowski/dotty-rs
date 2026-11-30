import example.FieldInitializerReads
import java.lang.reflect.Modifier
object ScalaConsumer {
  var checks=0
  def check(ok: Boolean): Unit = {checks+=1;assert(ok,s"check $checks")}
  def eq(a: Float,b: Float): Boolean = java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  def eq(a: Double,b: Double): Boolean = java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def main(args: Array[String]): Unit = {
    for(seed <- Array(Int.MinValue,Int.MaxValue,-9,0,1,7,999)) {
      val p=new FieldInitializerReads(seed);val other=new FieldInitializerReads(seed+1)
      check(p.getSeedI()==seed);check(p.getCurrentI()==seed);check(p.getSnapshotI()==seed);check(p.getMirrorI()==seed);check(p.getFinalI()==seed)
      val valuesI=Array(Int.MinValue,Int.MaxValue,-9,0,999)
      for(round <- valuesI.indices) {
        val x=valuesI(round);val y=valuesI((round+1)%valuesI.length);val old=if round==0 then seed else valuesI(round)
        p.setI(x)
        check(p.getCurrentI()==x);check(p.getMirrorI()==old);check(p.getSeedI()==seed);check(p.getSnapshotI()==seed);check(p.getFinalI()==seed)
        p.setMirrorI(y)
        check(p.getCurrentI()==x);check(p.getMirrorI()==y);check(p.getSnapshotI()==seed);check(p.getFinalI()==seed);check(other.getCurrentI()==seed+1);check(other.getMirrorI()==seed+1)
      }
      check(p.getSeedB()==true);check(p.getCurrentB()==true);check(p.getSnapshotB()==true);check(p.getMirrorB()==true);check(p.getFinalB()==true)
      val valuesB=Array(false,true,false,true,false)
      for(round <- valuesB.indices) {
        val x=valuesB(round);val y=valuesB((round+1)%valuesB.length);val old=if round==0 then true else valuesB(round)
        p.setB(x)
        check(p.getCurrentB()==x);check(p.getMirrorB()==old);check(p.getSeedB()==true);check(p.getSnapshotB()==true);check(p.getFinalB()==true)
        p.setMirrorB(y)
        check(p.getCurrentB()==x);check(p.getMirrorB()==y);check(p.getSnapshotB()==true);check(p.getFinalB()==true);check(other.getCurrentB()==true);check(other.getMirrorB()==true)
      }
      check(p.getSeedL()==Long.MinValue);check(p.getCurrentL()==Long.MinValue);check(p.getSnapshotL()==Long.MinValue);check(p.getMirrorL()==Long.MinValue);check(p.getFinalL()==Long.MinValue)
      val valuesL=Array(Long.MaxValue,-9L,0L,1L,Long.MinValue)
      for(round <- valuesL.indices) {
        val x=valuesL(round);val y=valuesL((round+1)%valuesL.length);val old=if round==0 then Long.MinValue else valuesL(round)
        p.setL(x)
        check(p.getCurrentL()==x);check(p.getMirrorL()==old);check(p.getSeedL()==Long.MinValue);check(p.getSnapshotL()==Long.MinValue);check(p.getFinalL()==Long.MinValue)
        p.setMirrorL(y)
        check(p.getCurrentL()==x);check(p.getMirrorL()==y);check(p.getSnapshotL()==Long.MinValue);check(p.getFinalL()==Long.MinValue);check(other.getCurrentL()==Long.MinValue);check(other.getMirrorL()==Long.MinValue)
      }
      check(eq(p.getSeedF(),-0.0f));check(eq(p.getCurrentF(),-0.0f));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getMirrorF(),-0.0f));check(eq(p.getFinalF(),-0.0f))
      val valuesF=Array(Float.MinPositiveValue,1.5f,0.0f,-0.0f,Float.MaxValue)
      for(round <- valuesF.indices) {
        val x=valuesF(round);val y=valuesF((round+1)%valuesF.length);val old=if round==0 then -0.0f else valuesF(round)
        p.setF(x)
        check(eq(p.getCurrentF(),x));check(eq(p.getMirrorF(),old));check(eq(p.getSeedF(),-0.0f));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getFinalF(),-0.0f))
        p.setMirrorF(y)
        check(eq(p.getCurrentF(),x));check(eq(p.getMirrorF(),y));check(eq(p.getSnapshotF(),-0.0f));check(eq(p.getFinalF(),-0.0f));check(eq(other.getCurrentF(),-0.0f));check(eq(other.getMirrorF(),-0.0f))
      }
      check(eq(p.getSeedD(),Double.MinPositiveValue));check(eq(p.getCurrentD(),Double.MinPositiveValue));check(eq(p.getSnapshotD(),Double.MinPositiveValue));check(eq(p.getMirrorD(),Double.MinPositiveValue));check(eq(p.getFinalD(),Double.MinPositiveValue))
      val valuesD=Array(-0.0d,0.0d,Double.MaxValue,2.5d,Double.MinPositiveValue)
      for(round <- valuesD.indices) {
        val x=valuesD(round);val y=valuesD((round+1)%valuesD.length);val old=if round==0 then Double.MinPositiveValue else valuesD(round)
        p.setD(x)
        check(eq(p.getCurrentD(),x));check(eq(p.getMirrorD(),old));check(eq(p.getSeedD(),Double.MinPositiveValue));check(eq(p.getSnapshotD(),Double.MinPositiveValue));check(eq(p.getFinalD(),Double.MinPositiveValue))
        p.setMirrorD(y)
        check(eq(p.getCurrentD(),x));check(eq(p.getMirrorD(),y));check(eq(p.getSnapshotD(),Double.MinPositiveValue));check(eq(p.getFinalD(),Double.MinPositiveValue));check(eq(other.getCurrentD(),Double.MinPositiveValue));check(eq(other.getMirrorD(),Double.MinPositiveValue))
      }
    }
    val names=Array("seedI","currentI","snapshotI","mirrorI","finalI","seedB","currentB","snapshotB","mirrorB","finalB","seedL","currentL","snapshotL","mirrorL","finalL","seedF","currentF","snapshotF","mirrorF","finalF","seedD","currentD","snapshotD","mirrorD","finalD")
    val types=Array(classOf[Int],classOf[Int],classOf[Int],classOf[Int],classOf[Int],classOf[Boolean],classOf[Boolean],classOf[Boolean],classOf[Boolean],classOf[Boolean],classOf[Long],classOf[Long],classOf[Long],classOf[Long],classOf[Long],classOf[Float],classOf[Float],classOf[Float],classOf[Float],classOf[Float],classOf[Double],classOf[Double],classOf[Double],classOf[Double],classOf[Double])
    for(i <- names.indices) {
      val field=classOf[FieldInitializerReads].getDeclaredField(names(i));check(Modifier.isPrivate(field.getModifiers()) && Modifier.isFinal(field.getModifiers())==(i%5==0 || i%5==2 || i%5==4));check(field.getType()==types(i))
    }
    check(classOf[FieldInitializerReads].getDeclaredFields().length==names.length)
    println(s"OK $checks checks")
  }
}
