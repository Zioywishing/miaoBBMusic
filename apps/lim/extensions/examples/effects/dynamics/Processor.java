package mbx.effect;

public final class Processor extends Base {
    @Override Stage build(int rate, float[] v) {
        return new Dynamics(rate,new float[]{1,100*v[0],100*v[1],100*v[2],flag(v[3])});
    }

    private static final class Dynamics extends Stage {
        final double threshold, slope, makeup, attack, release, feed, lowPass;
        final Delay left, right;
        final Biquad presence;
        double envelope;

        Dynamics(int rate, float[] p) {
            super(p[4]);
            double c = p[1] / 100.0;
            threshold = -10 - 18 * c;
            slope = 1 / (1 + 4.5 * c) - 1;
            makeup = Math.min(10, threshold * slope * 0.42);
            attack = Math.exp(-1 / (rate * 0.008));
            release = Math.exp(-1 / (rate * 0.18));
            feed = p[2] / 100.0 * Math.pow(10, -4.5 / 20);
            lowPass = 1 - Math.exp(-2 * Math.PI * 700 / rate);
            left = new Delay(Math.round(rate * 0.00025f));
            right = new Delay(left.samples.length);
            presence = p[3] > 0 ? Biquad.bell(rate, 3000, p[3] * 0.04, 0.9) : null;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            if (slope != 0) {
                double peak = Math.max(Math.abs(x.l), Math.abs(x.r));
                envelope = peak + (peak > envelope ? attack : release) * (envelope - peak);
                double delta = 20 * Math.log10(envelope + 1e-12) - threshold;
                double knee = delta <= -3 ? 0 : delta < 3 ? (delta + 3) * (delta + 3) / 12 : delta;
                double gain = Math.pow(10, (makeup + slope * knee) / 20);
                x.l *= gain;
                x.r *= gain;
            }
            if (stereo && feed != 0) {
                left.filtered += lowPass * (left.exchange(x.l) - left.filtered);
                right.filtered += lowPass * (right.exchange(x.r) - right.filtered);
                x.l = (x.l + right.filtered * feed) / (1 + feed);
                x.r = (x.r + left.filtered * feed) / (1 + feed);
            }
            if (presence != null) presence.apply(x);
        }
    }

}
