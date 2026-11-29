package example
class NumericFields {
  private var whole: Long = 9000000000L
  private var fraction: Float = -0.0f
  private var precise: Double = 4.9e-324
  private var copied: Long = -9223372036854775808L
  private var visits: Int = 0
  private var enabled: Boolean = true
  def getL(): Long = whole
  def getF(): Float = fraction
  def getD(): Double = precise
  def explicitL(): Long = this.whole
  def explicitF(): Float = this.fraction
  def explicitD(): Double = this.precise
  def setL(whole: Long): Unit = {this.whole = whole}
  def setF(fraction: Float): Unit = {this.fraction = fraction}
  def setD(precise: Double): Unit = {this.precise = precise}
  def setAll(l: Long, f: Float, d: Double): Unit = {whole = l; fraction = f; precise = d}
  def chooseL(b: Boolean, x: Long): Long = if b then whole else x
  def chooseF(b: Boolean, x: Float): Float = if b then fraction else x
  def chooseD(b: Boolean, x: Double): Double = if b then precise else x
  def chooseSet(b: Boolean,l: Long,f: Float,d: Double): Unit = {whole = if b then l else whole; fraction = if b then f else fraction; precise = if b then d else precise}
  def matched(i: Int, x: Double): Double = i match {case 0 => precise;case _ => x}
  def matchSet(i: Int,x: Float,y: Float): Unit = {fraction = i match {case 0 => x;case _ => y}}
  def loop(n: Int,l: Long,f: Float,d: Double): Unit = {var i: Int = n;while i > 0 do {setAll(l,f,d);visits = visits + 1;i = i - 1}}
  def shadow(): Long = {val whole: Long = 17L;whole}
  def copy(): Long = {copied = whole;copied}
  def getCopied(): Long = copied
  def idD(x: Double): Double = x
  def throughCall(): Double = idD(precise)
  def returned(): Double = return precise
  def discarded(): Int = {whole;fraction;precise;7}
  def markL(x: Long): Long = {visits = visits * 10 + 1;x}
  def markF(x: Float): Float = {visits = visits * 10 + 2;x}
  def markD(x: Double): Double = {visits = visits * 10 + 3;x}
  def ordered(l: Long,f: Float,d: Double): Unit = {whole = markL(l);fraction = markF(f);precise = markD(d)}
  def failF(z: Int): Float = {val unused: Int = 1 / z;fraction}
  def exceptional(l: Long,z: Int,d: Double): Unit = {whole = markL(l);fraction = failF(z);precise = markD(d)}
  def trace(): Int = visits
  def resetTrace(): Unit = {visits = 0}
  def toggle(enabled: Boolean): Unit = {this.enabled = enabled}
  def isEnabled(): Boolean = enabled
}
