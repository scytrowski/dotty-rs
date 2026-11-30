package example
class BoxI(seed: Int) {
  private val initial: Int = seed
  private var current: Int = seed
  private val snapshot: Int = this.current
  private var mirror: Int = seed
  def getInitial(): Int = initial
  def getCurrent(): Int = current
  def getSnapshot(): Int = snapshot
  def getMirror(): Int = mirror
  def setCurrent(x: Int): Unit = current = x
  def setMirror(x: Int): Unit = this.mirror = x
  def echo(seed: Int): Int = seed
}
class BoxB(seed: Boolean) {
  private val initial: Boolean = seed
  private var current: Boolean = seed
  private val snapshot: Boolean = this.current
  private var mirror: Boolean = seed
  def getInitial(): Boolean = initial
  def getCurrent(): Boolean = current
  def getSnapshot(): Boolean = snapshot
  def getMirror(): Boolean = mirror
  def setCurrent(x: Boolean): Unit = current = x
  def setMirror(x: Boolean): Unit = this.mirror = x
  def echo(seed: Boolean): Boolean = seed
}
class BoxL(seed: Long) {
  private val initial: Long = seed
  private var current: Long = seed
  private val snapshot: Long = this.current
  private var mirror: Long = seed
  def getInitial(): Long = initial
  def getCurrent(): Long = current
  def getSnapshot(): Long = snapshot
  def getMirror(): Long = mirror
  def setCurrent(x: Long): Unit = current = x
  def setMirror(x: Long): Unit = this.mirror = x
  def echo(seed: Long): Long = seed
}
class BoxF(seed: Float) {
  private val initial: Float = seed
  private var current: Float = seed
  private val snapshot: Float = this.current
  private var mirror: Float = seed
  def getInitial(): Float = initial
  def getCurrent(): Float = current
  def getSnapshot(): Float = snapshot
  def getMirror(): Float = mirror
  def setCurrent(x: Float): Unit = current = x
  def setMirror(x: Float): Unit = this.mirror = x
  def echo(seed: Float): Float = seed
}
class BoxD(seed: Double) {
  private val initial: Double = seed
  private var current: Double = seed
  private val snapshot: Double = this.current
  private var mirror: Double = seed
  def getInitial(): Double = initial
  def getCurrent(): Double = current
  def getSnapshot(): Double = snapshot
  def getMirror(): Double = mirror
  def setCurrent(x: Double): Unit = current = x
  def setMirror(x: Double): Unit = this.mirror = x
  def echo(seed: Double): Double = seed
}
class Factory {
  def makeI(value: Int): BoxI = new BoxI(value)
  def makeB(value: Boolean): BoxB = new BoxB(value)
  def makeL(value: Long): BoxL = new BoxL(value)
  def makeF(value: Float): BoxF = new BoxF(value)
  def makeD(value: Double): BoxD = new BoxD(value)
}
