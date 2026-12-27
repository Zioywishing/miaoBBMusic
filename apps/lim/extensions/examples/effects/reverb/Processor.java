package mbx.effect;

public final class Processor extends Base {
    @Override Stage build(int rate, float[] v) {
        return new Reverb(rate,new float[]{1,80*v[0],.2f+.72f*v[1],.1f+.75f*v[2],
                60*v[3],100*v[4],flag(v[5])});
    }

    private static final class Reverb extends Stage {
        static final int[] COMBS = {1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617};
        static final int[] ALLPASS = {556, 441, 341, 225};
        final Delay[] left, right;
        final Delay preL, preR;
        final double feedback, damping, dry, direct, cross;

        Reverb(int rate, float[] p) {
            super(p[6]);
            left = taps(rate, 0);
            right = taps(rate, 23);
            int delay = Math.round(p[4] * rate / 1000);
            preL = delay > 0 ? new Delay(delay) : null;
            preR = delay > 0 ? new Delay(delay) : null;
            feedback = 0.28 + p[2] * 0.67;
            damping = p[3] * 0.85;
            dry = Math.cos(p[1] * Math.PI / 200);
            double wet = 2.8 * Math.sin(p[1] * Math.PI / 200);
            direct = wet * (1 + p[5] / 100.0) / 2;
            cross = wet - direct;
        }

        private static Delay[] taps(int rate, int offset) {
            Delay[] taps = new Delay[COMBS.length + ALLPASS.length];
            for (int i = 0; i < taps.length; i++) {
                int len = i < COMBS.length ? COMBS[i] : ALLPASS[i - COMBS.length];
                taps[i] = new Delay(Math.round((len + offset) * (rate / 44100f)));
            }
            return taps;
        }

        private double diffuse(double input, Delay[] taps) {
            double sum = 0;
            for (int i = 0; i < COMBS.length; i++) {
                Delay tap = taps[i];
                double old = tap.samples[tap.cursor];
                tap.filtered = old + damping * (tap.filtered - old);
                tap.exchange(input + tap.filtered * feedback);
                sum += old;
            }
            for (int i = COMBS.length; i < taps.length; i++) {
                Delay tap = taps[i];
                double old = tap.samples[tap.cursor];
                double value = sum + 0.5 * old;
                tap.exchange(value);
                sum = old - 0.5 * value;
            }
            return sum;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            double l = (0.75 * x.l + 0.25 * x.r) * 0.022;
            double r = (0.75 * x.r + 0.25 * x.l) * 0.022;
            l = diffuse(preL == null ? l : preL.exchange(l), left);
            r = diffuse(preR == null ? r : preR.exchange(r), right);
            x.l = dry * x.l + direct * l + cross * r;
            x.r = dry * x.r + direct * r + cross * l;
        }
    }
}
