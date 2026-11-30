import example.*
import java.lang.reflect.Modifier
object ScalaConsumer {
 var checks=0
 def check(ok: Boolean): Unit = {checks+=1;assert(ok,s"check $checks")}
 def eq(a: Float,b: Float): Boolean = a.isNaN && b.isNaN || java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
 def eq(a: Double,b: Double): Boolean = a.isNaN && b.isNaN || java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
 def main(args: Array[String]): Unit = {
  val factory=new Factory()
  val valuesI=Array[Int](Int.MinValue,-1,0,1,999,Int.MaxValue)
  for(i <- valuesI.indices) {
   val seed=valuesI(i);val x=valuesI((i+1)%valuesI.length);val y=valuesI((i+2)%valuesI.length)
   val p=new BoxI(seed);val other=factory.makeI(seed)
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x)
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(name <- Array("initial","current","snapshot","mirror")) {
   val f=classOf[BoxI].getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name=="initial"||name=="snapshot"));check(f.getType()==classOf[Int])
  }
  check(classOf[BoxI].getDeclaredFields().length==4)
  check(classOf[BoxI].getConstructor(classOf[Int]).getParameterTypes().length==1)
  check(classOf[Factory].getMethod("makeI",classOf[Int]).getReturnType()==classOf[BoxI])
  val valuesB=Array[Boolean](false,true)
  for(i <- valuesB.indices) {
   val seed=valuesB(i);val x=valuesB((i+1)%valuesB.length);val y=valuesB((i+2)%valuesB.length)
   val p=new BoxB(seed);val other=factory.makeB(seed)
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x)
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(name <- Array("initial","current","snapshot","mirror")) {
   val f=classOf[BoxB].getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name=="initial"||name=="snapshot"));check(f.getType()==classOf[Boolean])
  }
  check(classOf[BoxB].getDeclaredFields().length==4)
  check(classOf[BoxB].getConstructor(classOf[Boolean]).getParameterTypes().length==1)
  check(classOf[Factory].getMethod("makeB",classOf[Boolean]).getReturnType()==classOf[BoxB])
  val valuesL=Array[Long](Long.MinValue,-9000000000L,-1L,0L,1L,9000000000L,Long.MaxValue)
  for(i <- valuesL.indices) {
   val seed=valuesL(i);val x=valuesL((i+1)%valuesL.length);val y=valuesL((i+2)%valuesL.length)
   val p=new BoxL(seed);val other=factory.makeL(seed)
   check(p.getInitial()==seed);check(p.getCurrent()==seed);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   check(p.echo(x)==x)
   p.setCurrent(x);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==seed);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
   p.setMirror(y);check(p.getInitial()==seed);check(p.getCurrent()==x);check(p.getSnapshot()==seed);check(p.getMirror()==y);check(other.getInitial()==seed);check(other.getCurrent()==seed);check(other.getSnapshot()==seed);check(other.getMirror()==seed);
  }
  for(name <- Array("initial","current","snapshot","mirror")) {
   val f=classOf[BoxL].getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name=="initial"||name=="snapshot"));check(f.getType()==classOf[Long])
  }
  check(classOf[BoxL].getDeclaredFields().length==4)
  check(classOf[BoxL].getConstructor(classOf[Long]).getParameterTypes().length==1)
  check(classOf[Factory].getMethod("makeL",classOf[Long]).getReturnType()==classOf[BoxL])
  val valuesF=Array[Float](-Float.MaxValue,-1.5f,-0.0f,0.0f,Float.MinPositiveValue,1.5f,Float.MaxValue,Float.NegativeInfinity,Float.PositiveInfinity,Float.NaN)
  for(i <- valuesF.indices) {
   val seed=valuesF(i);val x=valuesF((i+1)%valuesF.length);val y=valuesF((i+2)%valuesF.length)
   val p=new BoxF(seed);val other=factory.makeF(seed)
   check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),seed));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   check(eq(p.echo(x),x))
   p.setCurrent(x);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   p.setMirror(y);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),y));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
  }
  for(name <- Array("initial","current","snapshot","mirror")) {
   val f=classOf[BoxF].getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name=="initial"||name=="snapshot"));check(f.getType()==classOf[Float])
  }
  check(classOf[BoxF].getDeclaredFields().length==4)
  check(classOf[BoxF].getConstructor(classOf[Float]).getParameterTypes().length==1)
  check(classOf[Factory].getMethod("makeF",classOf[Float]).getReturnType()==classOf[BoxF])
  val valuesD=Array[Double](-Double.MaxValue,-1.5d,-0.0d,0.0d,Double.MinPositiveValue,1.5d,Double.MaxValue,Double.NegativeInfinity,Double.PositiveInfinity,Double.NaN)
  for(i <- valuesD.indices) {
   val seed=valuesD(i);val x=valuesD((i+1)%valuesD.length);val y=valuesD((i+2)%valuesD.length)
   val p=new BoxD(seed);val other=factory.makeD(seed)
   check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),seed));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   check(eq(p.echo(x),x))
   p.setCurrent(x);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),seed));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
   p.setMirror(y);check(eq(p.getInitial(),seed));check(eq(p.getCurrent(),x));check(eq(p.getSnapshot(),seed));check(eq(p.getMirror(),y));check(eq(other.getInitial(),seed));check(eq(other.getCurrent(),seed));check(eq(other.getSnapshot(),seed));check(eq(other.getMirror(),seed));
  }
  for(name <- Array("initial","current","snapshot","mirror")) {
   val f=classOf[BoxD].getDeclaredField(name);check(Modifier.isPrivate(f.getModifiers())&&Modifier.isFinal(f.getModifiers())==(name=="initial"||name=="snapshot"));check(f.getType()==classOf[Double])
  }
  check(classOf[BoxD].getDeclaredFields().length==4)
  check(classOf[BoxD].getConstructor(classOf[Double]).getParameterTypes().length==1)
  check(classOf[Factory].getMethod("makeD",classOf[Double]).getReturnType()==classOf[BoxD])
  println(s"OK $checks checks")
 }
}
