package example
class PrimitiveVals(initial: Int) {
  private val seed: Int = initial
  private val flag: Boolean = true
  private val whole: Long = 9000000000L
  private val low: Long = -9223372036854775808L
  private val high: Long = 9223372036854775807L
  private val ratio: Float = -0.0f
  private val precise: Double = 4.9e-324
  private var scratch: Long = 0L
  private var copies: Int = 0
  def getSeed(): Int = seed
  def getB(): Boolean = flag
  def getL(): Long = whole
  def getF(): Float = ratio
  def getD(): Double = precise
  def getMin(): Long = low
  def getMax(): Long = high
  def explicitSeed(): Int = this.seed
  def explicitB(): Boolean = this.flag
  def explicitL(): Long = this.whole
  def explicitF(): Float = this.ratio
  def explicitD(): Double = this.precise
  def chooseI(b: Boolean, x: Int): Int = if b then seed else x
  def chooseB(b: Boolean, x: Boolean): Boolean = if b then flag else x
  def chooseL(b: Boolean, x: Long): Long = if b then whole else x
  def chooseF(b: Boolean, x: Float): Float = if b then ratio else x
  def chooseD(b: Boolean, x: Double): Double = if b then precise else x
  def matched(i: Int, x: Double): Double = i match {case 0 => precise;case _ => x}
  def shadow(whole: Long): Long = whole
  def local(): Long = {val whole: Long = 17L;whole}
  def idD(x: Double): Double = x
  def throughCall(): Double = idD(precise)
  def returned(): Double = return precise
  def discarded(): Int = {seed;flag;whole;ratio;precise;7}
  def copy(): Unit = {scratch = whole;copies = copies + 1}
  def setScratch(x: Long): Unit = {scratch = x}
  def getScratch(): Long = scratch
  def getCopies(): Int = copies
  def reset(): Unit = {scratch = 0L;copies = 0}
  def copyLoop(n: Int): Unit = {var i: Int = n;while i > 0 do {copy();i = i - 1}}
  def seedWhenEnabled(): Int = if flag then seed else 0
}
