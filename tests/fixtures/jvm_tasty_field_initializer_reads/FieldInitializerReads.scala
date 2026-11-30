package example
class FieldInitializerReads(initial: Int) {
  private val seedI: Int = initial
  private var currentI: Int = seedI
  private val snapshotI: Int = this.currentI
  private var mirrorI: Int = currentI
  private val finalI: Int = snapshotI
  private val seedB: Boolean = true
  private var currentB: Boolean = seedB
  private val snapshotB: Boolean = this.currentB
  private var mirrorB: Boolean = currentB
  private val finalB: Boolean = snapshotB
  private val seedL: Long = -9223372036854775808L
  private var currentL: Long = seedL
  private val snapshotL: Long = this.currentL
  private var mirrorL: Long = currentL
  private val finalL: Long = snapshotL
  private val seedF: Float = -0.0f
  private var currentF: Float = seedF
  private val snapshotF: Float = this.currentF
  private var mirrorF: Float = currentF
  private val finalF: Float = snapshotF
  private val seedD: Double = 4.9e-324
  private var currentD: Double = seedD
  private val snapshotD: Double = this.currentD
  private var mirrorD: Double = currentD
  private val finalD: Double = snapshotD
  def getSeedI(): Int = seedI
  def getCurrentI(): Int = currentI
  def getSnapshotI(): Int = snapshotI
  def getMirrorI(): Int = mirrorI
  def getFinalI(): Int = finalI
  def setI(x: Int): Unit = currentI = x
  def setMirrorI(x: Int): Unit = this.mirrorI = x
  def getSeedB(): Boolean = seedB
  def getCurrentB(): Boolean = currentB
  def getSnapshotB(): Boolean = snapshotB
  def getMirrorB(): Boolean = mirrorB
  def getFinalB(): Boolean = finalB
  def setB(x: Boolean): Unit = currentB = x
  def setMirrorB(x: Boolean): Unit = this.mirrorB = x
  def getSeedL(): Long = seedL
  def getCurrentL(): Long = currentL
  def getSnapshotL(): Long = snapshotL
  def getMirrorL(): Long = mirrorL
  def getFinalL(): Long = finalL
  def setL(x: Long): Unit = currentL = x
  def setMirrorL(x: Long): Unit = this.mirrorL = x
  def getSeedF(): Float = seedF
  def getCurrentF(): Float = currentF
  def getSnapshotF(): Float = snapshotF
  def getMirrorF(): Float = mirrorF
  def getFinalF(): Float = finalF
  def setF(x: Float): Unit = currentF = x
  def setMirrorF(x: Float): Unit = this.mirrorF = x
  def getSeedD(): Double = seedD
  def getCurrentD(): Double = currentD
  def getSnapshotD(): Double = snapshotD
  def getMirrorD(): Double = mirrorD
  def getFinalD(): Double = finalD
  def setD(x: Double): Unit = currentD = x
  def setMirrorD(x: Double): Unit = this.mirrorD = x
}
