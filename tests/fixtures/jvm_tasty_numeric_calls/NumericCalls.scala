package example
class NumericCalls {
  private var visits: Int = 0
  def idL(x: Long): Long = x
  def explicitL(x: Long): Long = this.idL(x)
  def nestedL(x: Long): Long = idL(idL(x))
  def noargL(): Long = 7L
  def noargCallL(): Long = noargL()
  def localL(x: Long): Long = {val y: Long = idL(x); y}
  def assignL(x: Long): Long = {var y: Long = 7L; y = idL(x); y}
  def chooseL(b: Boolean, x: Long): Long = if b then idL(x) else 7L
  def argumentL(b: Boolean, x: Long): Long = idL(if b then x else 7L)
  def matchedL(i: Int, x: Long): Long = i match {case 0 => idL(x); case _ => 7L}
  def matchArgL(i: Int, x: Long): Long = idL(i match {case 0 => x; case _ => 7L})
  def returnedL(x: Long): Long = {return idL(x); 7L}
  def discardL(x: Long): Unit = {idL(x); ()}
  def ascribedL(x: Long): Long = (idL(x): Long)
  def secondL(x: Long, y: Long): Long = y
  def orderedL(x: Long, y: Long): Long = {var state: Long = x; secondL({state = y; state}, state)}
  def onceL(x: Long, y: Long): Long = {var n: Int = 0; val r: Long = secondL({n = n + 1; x}, {n = n + 1; y}); if n == 2 then r else x}
  def loopL(x: Long): Long = {var n: Int = 0; var r: Long = 7L; while n < 2 do {r = idL(x); n = n + 1}; r}
  def predicateL(x: Long): Boolean = true
  def intValueL(x: Long): Int = 2
  def guardedL(i: Int, x: Long): Long = i match {case 0 if predicateL(x) => idL(x); case _ => 7L}
  def exceptionalL(x: Long, z: Int): Long = secondL({val n: Int = 1 / z; x}, x)
  def skippedL(x: Long, z: Int): Boolean = false && predicateL({val n: Int = 1 / z; x})
  def callIntL(x: Long): Int = intValueL(x)
  def idF(x: Float): Float = x
  def explicitF(x: Float): Float = this.idF(x)
  def nestedF(x: Float): Float = idF(idF(x))
  def noargF(): Float = 1.5f
  def noargCallF(): Float = noargF()
  def localF(x: Float): Float = {val y: Float = idF(x); y}
  def assignF(x: Float): Float = {var y: Float = 1.5f; y = idF(x); y}
  def chooseF(b: Boolean, x: Float): Float = if b then idF(x) else 1.5f
  def argumentF(b: Boolean, x: Float): Float = idF(if b then x else 1.5f)
  def matchedF(i: Int, x: Float): Float = i match {case 0 => idF(x); case _ => 1.5f}
  def matchArgF(i: Int, x: Float): Float = idF(i match {case 0 => x; case _ => 1.5f})
  def returnedF(x: Float): Float = {return idF(x); 1.5f}
  def discardF(x: Float): Unit = {idF(x); ()}
  def ascribedF(x: Float): Float = (idF(x): Float)
  def secondF(x: Float, y: Float): Float = y
  def orderedF(x: Float, y: Float): Float = {var state: Float = x; secondF({state = y; state}, state)}
  def onceF(x: Float, y: Float): Float = {var n: Int = 0; val r: Float = secondF({n = n + 1; x}, {n = n + 1; y}); if n == 2 then r else x}
  def loopF(x: Float): Float = {var n: Int = 0; var r: Float = 1.5f; while n < 2 do {r = idF(x); n = n + 1}; r}
  def predicateF(x: Float): Boolean = true
  def intValueF(x: Float): Int = 2
  def guardedF(i: Int, x: Float): Float = i match {case 0 if predicateF(x) => idF(x); case _ => 1.5f}
  def exceptionalF(x: Float, z: Int): Float = secondF({val n: Int = 1 / z; x}, x)
  def skippedF(x: Float, z: Int): Boolean = false && predicateF({val n: Int = 1 / z; x})
  def callIntF(x: Float): Int = intValueF(x)
  def idD(x: Double): Double = x
  def explicitD(x: Double): Double = this.idD(x)
  def nestedD(x: Double): Double = idD(idD(x))
  def noargD(): Double = 1.5d
  def noargCallD(): Double = noargD()
  def localD(x: Double): Double = {val y: Double = idD(x); y}
  def assignD(x: Double): Double = {var y: Double = 1.5d; y = idD(x); y}
  def chooseD(b: Boolean, x: Double): Double = if b then idD(x) else 1.5d
  def argumentD(b: Boolean, x: Double): Double = idD(if b then x else 1.5d)
  def matchedD(i: Int, x: Double): Double = i match {case 0 => idD(x); case _ => 1.5d}
  def matchArgD(i: Int, x: Double): Double = idD(i match {case 0 => x; case _ => 1.5d})
  def returnedD(x: Double): Double = {return idD(x); 1.5d}
  def discardD(x: Double): Unit = {idD(x); ()}
  def ascribedD(x: Double): Double = (idD(x): Double)
  def secondD(x: Double, y: Double): Double = y
  def orderedD(x: Double, y: Double): Double = {var state: Double = x; secondD({state = y; state}, state)}
  def onceD(x: Double, y: Double): Double = {var n: Int = 0; val r: Double = secondD({n = n + 1; x}, {n = n + 1; y}); if n == 2 then r else x}
  def loopD(x: Double): Double = {var n: Int = 0; var r: Double = 1.5d; while n < 2 do {r = idD(x); n = n + 1}; r}
  def predicateD(x: Double): Boolean = true
  def intValueD(x: Double): Int = 2
  def guardedD(i: Int, x: Double): Double = i match {case 0 if predicateD(x) => idD(x); case _ => 1.5d}
  def exceptionalD(x: Double, z: Int): Double = secondD({val n: Int = 1 / z; x}, x)
  def skippedD(x: Double, z: Int): Boolean = false && predicateD({val n: Int = 1 / z; x})
  def callIntD(x: Double): Int = intValueD(x)
  def mixed(i: Int, j: Long, b: Boolean, f: Float, d: Double, tail: Long): Double = d
  def mixedCall(i: Int, j: Long, b: Boolean, f: Float, d: Double, tail: Long): Double = this.mixed(i, j, b, f, d, tail)
  def hitL(x: Long): Long = {visits = visits + 1; x}
  def hitF(x: Float): Float = {visits = visits + 1; x}
  def hitD(x: Double): Double = {visits = visits + 1; x}
  def calleeEffects(x: Long, y: Float, z: Double): Int = {visits = 0; hitL(x); hitF(y); hitD(z); visits}
  def earlyFailure(z: Int): Double = {visits = 0; secondD({val n: Int = 1 / z; 0.0d}, hitD(1.0d))}
  def skippedNumeric(x: Long): Boolean = false && predicateL(hitL(x))
  def read(): Int = visits
}
