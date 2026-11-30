package example

class LocalI(seed: Int) {
  private val initial: Int = seed
  private var state: Int = seed
  def id(x: Int): Int = x
  def value(x: Int): Int = {val result: Int = x;result}
  def literal(): Int = {val result = 7;result}
  def mutable(x: Int): Int = {var result: Int = x;result}
  def run(x: Int, flag: Boolean): Int = {
    var result: Int = x
    val copy: Int = result
    result = this.id(copy)
    var running: Boolean = flag
    while running do {result = initial;running = false}
    result
  }
  def nested(x: Int): Int = {val copy: Int = x;{var result: Int = copy;result = this.id(result);result}}
  def shadow(x: Int): Int = {val x: Int = initial;x}
  def choose(x: Int, key: Int): Int = key match {case 0 => {val result: Int = x;result};case _ => {val result: Int = initial;result}}
  def early(x: Int, flag: Boolean): Int = {var result: Int = x;if flag then return result;result = initial;result}
  def put(x: Int): Unit = {val result: Int = x;state = result}
  def discard(x: Int): Unit = {val result: Int = x;result}
  def get(): Int = state
}

class LocalB(seed: Boolean) {
  private val initial: Boolean = seed
  private var state: Boolean = seed
  def id(x: Boolean): Boolean = x
  def value(x: Boolean): Boolean = {val result: Boolean = x;result}
  def literal(): Boolean = {val result = true;result}
  def mutable(x: Boolean): Boolean = {var result: Boolean = x;result}
  def run(x: Boolean, flag: Boolean): Boolean = {
    var result: Boolean = x
    val copy: Boolean = result
    result = this.id(copy)
    var running: Boolean = flag
    while running do {result = initial;running = false}
    result
  }
  def nested(x: Boolean): Boolean = {val copy: Boolean = x;{var result: Boolean = copy;result = this.id(result);result}}
  def shadow(x: Boolean): Boolean = {val x: Boolean = initial;x}
  def choose(x: Boolean, key: Int): Boolean = key match {case 0 => {val result: Boolean = x;result};case _ => {val result: Boolean = initial;result}}
  def early(x: Boolean, flag: Boolean): Boolean = {var result: Boolean = x;if flag then return result;result = initial;result}
  def put(x: Boolean): Unit = {val result: Boolean = x;state = result}
  def discard(x: Boolean): Unit = {val result: Boolean = x;result}
  def get(): Boolean = state
}

class LocalL(seed: Long) {
  private val initial: Long = seed
  private var state: Long = seed
  def id(x: Long): Long = x
  def value(x: Long): Long = {val result: Long = x;result}
  def literal(): Long = {val result = 9000000000L;result}
  def mutable(x: Long): Long = {var result: Long = x;result}
  def run(x: Long, flag: Boolean): Long = {
    var result: Long = x
    val copy: Long = result
    result = this.id(copy)
    var running: Boolean = flag
    while running do {result = initial;running = false}
    result
  }
  def nested(x: Long): Long = {val copy: Long = x;{var result: Long = copy;result = this.id(result);result}}
  def shadow(x: Long): Long = {val x: Long = initial;x}
  def choose(x: Long, key: Int): Long = key match {case 0 => {val result: Long = x;result};case _ => {val result: Long = initial;result}}
  def early(x: Long, flag: Boolean): Long = {var result: Long = x;if flag then return result;result = initial;result}
  def put(x: Long): Unit = {val result: Long = x;state = result}
  def discard(x: Long): Unit = {val result: Long = x;result}
  def get(): Long = state
}

class LocalF(seed: Float) {
  private val initial: Float = seed
  private var state: Float = seed
  def id(x: Float): Float = x
  def value(x: Float): Float = {val result: Float = x;result}
  def literal(): Float = {val result = -0.0f;result}
  def mutable(x: Float): Float = {var result: Float = x;result}
  def run(x: Float, flag: Boolean): Float = {
    var result: Float = x
    val copy: Float = result
    result = this.id(copy)
    var running: Boolean = flag
    while running do {result = initial;running = false}
    result
  }
  def nested(x: Float): Float = {val copy: Float = x;{var result: Float = copy;result = this.id(result);result}}
  def shadow(x: Float): Float = {val x: Float = initial;x}
  def choose(x: Float, key: Int): Float = key match {case 0 => {val result: Float = x;result};case _ => {val result: Float = initial;result}}
  def early(x: Float, flag: Boolean): Float = {var result: Float = x;if flag then return result;result = initial;result}
  def put(x: Float): Unit = {val result: Float = x;state = result}
  def discard(x: Float): Unit = {val result: Float = x;result}
  def get(): Float = state
}

class LocalD(seed: Double) {
  private val initial: Double = seed
  private var state: Double = seed
  def id(x: Double): Double = x
  def value(x: Double): Double = {val result: Double = x;result}
  def literal(): Double = {val result = 4.9e-324;result}
  def mutable(x: Double): Double = {var result: Double = x;result}
  def run(x: Double, flag: Boolean): Double = {
    var result: Double = x
    val copy: Double = result
    result = this.id(copy)
    var running: Boolean = flag
    while running do {result = initial;running = false}
    result
  }
  def nested(x: Double): Double = {val copy: Double = x;{var result: Double = copy;result = this.id(result);result}}
  def shadow(x: Double): Double = {val x: Double = initial;x}
  def choose(x: Double, key: Int): Double = key match {case 0 => {val result: Double = x;result};case _ => {val result: Double = initial;result}}
  def early(x: Double, flag: Boolean): Double = {var result: Double = x;if flag then return result;result = initial;result}
  def put(x: Double): Unit = {val result: Double = x;state = result}
  def discard(x: Double): Unit = {val result: Double = x;result}
  def get(): Double = state
}

class Factory {
  def makeI(seed: Int): LocalI = new LocalI(seed)
  def makeB(seed: Boolean): LocalB = new LocalB(seed)
  def makeL(seed: Long): LocalL = new LocalL(seed)
  def makeF(seed: Float): LocalF = new LocalF(seed)
  def makeD(seed: Double): LocalD = new LocalD(seed)
}

class Mixed {
  def run(i: Int, b: Boolean, l: Long, f: Float, d: Double): Double = {
    val savedInt = i
    var flag = b
    val savedLong = l
    val savedFloat = f
    var result = d
    if flag then {result = d;flag = false}
    result
  }
}
