// 描画モード（D161）と、動いている間の描き方の選び方（D160）。viewer.js が使う。

/** 描画モード。coarse: 本当の形からのずれがこの画素数以下なら、粗い形で描く（0 = 使わない）。fine: 普段の形のずれがこの画素数を超えたら、
 *  細かい形で描く。most: 細かい形にするのは、普段の三角形がこの数以下の部品だけ。occlusion: ほかの部品に隠れた部品を描かない。
 *  slow: 1 コマの GPU の時間がこれ（ミリ秒）を超えたら、動いている間だけ軽く描く。 */
export const MODES = {
  auto: { coarse: 0.5, fine: 0.75, most: 1e5, occlusion: true, slow: 25 },
  quality: { coarse: 0, fine: 0.25, most: Infinity, occlusion: false, slow: Infinity },
  speed: { coarse: 1.5, fine: Infinity, most: 0, occlusion: true, slow: 12 },
};

/** 動いている間の描き方。fine = 画面の細かさに対する割合、coarse = 粗い形を使うときのずれの画素数の下限。遅いときは、上から順に試す。 */
export const PLANS = [{ fine: 1, edges: true, coarse: 0 }, { fine: 1, edges: true, coarse: 2 }, { fine: 0.5, edges: true, coarse: 2 },
  { fine: 0.5, edges: false, coarse: 2 }, { fine: 1, edges: false, coarse: 2 }];

/** 1 コマにかかった GPU の時間を測り、動いている間の描き方を選ぶ（内蔵 GPU で大きな形を回すとき）。塗る量と形の量のどちらが重いかは
 *  CAD データと GPU で違うので、試して速かったものにする。時間を測れない環境（EXT_disjoint_timer_query_webgl2 が無い）では、いつも普通に描く。 */
export class Pace {
  constructor(gl) {
    this.gl = gl; this.ext = gl.getExtension("EXT_disjoint_timer_query_webgl2"); this.wait = null; this.limit = MODES.auto.slow;
    this.reset();
  }

  /** 別の形を表示したら、測り直す。 */
  reset() { this.plan = 0; this.ms = []; this.slow = 0; this.trying = this.again = this.settled = false; }

  /** 1 コマ描く。draw には描き方を渡す。普通に描いたら true。 */
  frame(moving, draw) {
    const gl = this.gl, E = this.ext;
    this._read();
    const plan = moving ? this.plan : 0;
    if (!E || this.wait || !moving) draw(PLANS[plan]);
    else {
      const query = gl.createQuery();
      gl.beginQuery(E.TIME_ELAPSED_EXT, query); draw(PLANS[plan]); gl.endQuery(E.TIME_ELAPSED_EXT);
      this.wait = { query, plan };
    }
    return plan === 0;
  }

  _read() {
    const gl = this.gl, w = this.wait;
    if (!w || !gl.getQueryParameter(w.query, gl.QUERY_RESULT_AVAILABLE)) return;
    const ms = gl.getQueryParameter(w.query, gl.QUERY_RESULT) / 1e6, broken = gl.getParameter(this.ext.GPU_DISJOINT_EXT);
    gl.deleteQuery(w.query); this.wait = null;
    if (!broken && w.plan === this.plan) this.learn(ms);
  }

  /** 今の描き方でかかった時間（ミリ秒）から、次の描き方を決める。 */
  learn(ms) {
    this.ms[this.plan] = ms;
    if (this.plan === 0) {
      this.slow = ms > this.limit ? this.slow + 1 : 0;              // 1 回だけの遅れでは変えない
      if (this.slow >= 2 && !this.settled) { this.plan = 1; this.trying = true; }
    } else if (this.trying) {
      this.again = !this.again;
      if (ms <= this.limit) this.trying = this.again = false;
      else if (this.again) return;                                   // 切り替えた直後のコマには、形を送る時間などが混ざるので、もう 1 回測る
      else if (this.plan < PLANS.length - 1) this.plan++;
      else {                                                         // どれも間に合わない: いちばん速いもの。大して変わらなければ普通に描く
        const best = this.ms.indexOf(Math.min(...this.ms));
        this.plan = this.ms[best] < 0.8 * this.ms[0] ? best : 0;
        this.trying = false; this.settled = true;
      }
    } else if (ms < this.limit / 5) this.reset();                    // 拡大して軽くなったなど
  }
}
