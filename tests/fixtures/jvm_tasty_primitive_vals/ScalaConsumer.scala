import example.PrimitiveVals
import java.lang.reflect.Modifier
object ScalaConsumer {
  var checks=0
  def check(ok: Boolean): Unit = {checks+=1;assert(ok,s"check $checks")}
  def eq(a: Float,b: Float): Boolean = java.lang.Float.floatToRawIntBits(a)==java.lang.Float.floatToRawIntBits(b)
  def eq(a: Double,b: Double): Boolean = java.lang.Double.doubleToRawLongBits(a)==java.lang.Double.doubleToRawLongBits(b)
  def main(args: Array[String]): Unit = {
    for(seed <- Array(Int.MinValue,Int.MaxValue,-9,0,1,7,999)) {
      val p=new PrimitiveVals(seed);val other=new PrimitiveVals(seed+1)
      check(p.getSeed()==seed);check(p.explicitSeed()==seed);check(p.seedWhenEnabled()==seed)
      check(p.getB());check(p.explicitB());check(p.getL()==9000000000L);check(p.explicitL()==9000000000L)
      check(p.getMin()==Long.MinValue);check(p.getMax()==Long.MaxValue)
      check(eq(p.getF(),-0.0f));check(eq(p.explicitF(),-0.0f));check(eq(p.getD(),Double.MinPositiveValue));check(eq(p.explicitD(),Double.MinPositiveValue))
      check(p.chooseI(true,42)==seed);check(p.chooseI(false,42)==42);check(p.chooseB(true,false));check(!p.chooseB(false,false))
      check(p.chooseL(true,-9L)==9000000000L);check(p.chooseL(false,-9L)== -9L)
      check(eq(p.chooseF(true,1.5f),-0.0f));check(eq(p.chooseF(false,1.5f),1.5f))
      check(eq(p.chooseD(true,2.5d),Double.MinPositiveValue));check(eq(p.chooseD(false,2.5d),2.5d))
      check(eq(p.matched(0,2.5d),Double.MinPositiveValue));check(eq(p.matched(1,2.5d),2.5d))
      check(p.shadow(Long.MinValue+seed)==Long.MinValue+seed);check(p.local()==17L);check(p.explicitL()==9000000000L)
      check(eq(p.throughCall(),Double.MinPositiveValue));check(eq(p.returned(),Double.MinPositiveValue));check(p.discarded()==7)
      check(p.getScratch()==0L);check(p.getCopies()==0);p.setScratch(-9L);check(p.getScratch()== -9L);check(p.getL()==9000000000L)
      p.copy();check(p.getScratch()==9000000000L);check(p.getCopies()==1);p.reset();p.copyLoop(0);check(p.getScratch()==0L);check(p.getCopies()==0)
      p.copyLoop(3);check(p.getScratch()==9000000000L);check(p.getCopies()==3);check(other.getSeed()==seed+1);check(other.getScratch()==0L);check(other.getCopies()==0)
    }
    val names=Array("seed","flag","whole","low","high","ratio","precise","scratch","copies")
    val types=Array(classOf[Int],classOf[Boolean],classOf[Long],classOf[Long],classOf[Long],classOf[Float],classOf[Double],classOf[Long],classOf[Int])
    for(i <- names.indices) {
      val field=classOf[PrimitiveVals].getDeclaredField(names(i));check(Modifier.isPrivate(field.getModifiers()) && Modifier.isFinal(field.getModifiers())==(i<7));check(field.getType()==types(i))
    }
    check(classOf[PrimitiveVals].getDeclaredFields().length==names.length)
    println(s"OK $checks checks")
  }
}
