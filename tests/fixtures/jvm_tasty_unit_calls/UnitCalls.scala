package example
class UnitCalls {
  private var trace: Int = 0
  def reset(): Unit = {trace = 0}
  def read(): Int = trace
  def markI(x: Int): Int = {trace = trace * 10 + 1; x}
  def markL(x: Long): Long = {trace = trace * 10 + 2; x}
  def markB(x: Boolean): Boolean = {trace = trace * 10 + 3; x}
  def markF(x: Float): Float = {trace = trace * 10 + 4; x}
  def markD(x: Double): Double = {trace = trace * 10 + 5; x}
  def sink(i: Int, l: Long, b: Boolean, f: Float, d: Double): Unit = {trace = trace * 10 + 6}
  def forward(i: Int, l: Long, b: Boolean, f: Float, d: Double): Unit = this.sink(i,l,b,f,d)
  def ordered(i: Int, l: Long, b: Boolean, f: Float, d: Double): Unit = sink(markI(i),markL(l),markB(b),markF(f),markD(d))
  def failD(z: Int): Double = {val x: Int = 1 / z; 0.0d}
  def exceptional(z: Int): Unit = sink(markI(1),markL(2L),markB(true),markF(-0.0f),failD(z))
  def ping(): Unit = {trace = trace * 10 + 7}
  def noarg(): Unit = ping()
  def sequence(): Unit = {ping(); this.ping(); ()}
  def tail(): Unit = {val x: Int = 1; ping()}
  def statement(): Int = {ping(); 42}
  def choose(b: Boolean): Unit = if b then ping() else this.ping()
  def maybe(b: Boolean): Unit = if b then ping()
  def cases(i: Int): Unit = i match {case 0 => ping(); case _ => this.ping()}
  def loop(n: Int): Unit = {var i: Int = n; while i > 0 do {ping(); i = i - 1}}
  def early(b: Boolean): Unit = {if b then return; ping()}
  def returned(): Unit = return ping()
  def ascribed(): Unit = (ping(): Unit)
  def recur(n: Int): Unit = if n > 0 then {ping(); recur(n - 1)}
  def emptyIf(b: Boolean): Unit = if b then () else ()
  def emptyMaybe(b: Boolean): Unit = if b then ()
}
