package mbx.effect;

import com.miaobili.extension.AudioEffect;

/** Compiled into each effect, never into the application. */
abstract class Base implements AudioEffect {
    private static final double KNEE = 0.8912509381337456;
    private final Frame frame = new Frame();
    private Stage stage, previous;
    private int remaining, fade;
    static final class Frame { double l, r; }

    abstract Stage build(int rate, float[] parameters);

    @Override public final void configure(int rate, float[] values) {
        previous = null;
        stage = build(rate, values);
    }
    @Override public final void update(int rate, float[] values) {
        previous = stage;
        stage = build(rate, values);
        remaining = fade = Math.max(1, rate / 100);
    }
    @Override public final void process(double[] lr, boolean stereo) {
        double left = lr[0], right = lr[1];
        frame.l=lr[0];
        frame.r=lr[1];
        stage.apply(frame, stereo);
        lr[0]=stage.limit ? limit(frame.l) : frame.l;
        lr[1]=stage.limit ? limit(frame.r) : frame.r;
        if (previous != null) {
            frame.l = left;
            frame.r = right;
            previous.apply(frame, stereo);
            double keep = (double) remaining / fade;
            lr[0] += ((previous.limit ? limit(frame.l) : frame.l) - lr[0]) * keep;
            lr[1] += ((previous.limit ? limit(frame.r) : frame.r) - lr[1]) * keep;
            if (--remaining == 0) previous = null;
        }
    }
    static float flag(float v) { return v<.5f ? 0 : 1; }

    private static double limit(double input) {
        double magnitude = Math.abs(input);
        if (magnitude <= KNEE) return input;
        double limited = KNEE + (1 - KNEE) * Math.tanh((magnitude - KNEE) / (1 - KNEE));
        return Math.copySign(limited, input);
    }

    abstract static class Stage {
        final boolean limit;

        Stage(float limiter) {
            limit = limiter >= 0.5;
        }

        abstract void apply(Frame frame, boolean stereo);
    }

    // Direct form II transposed, with independent channel memory.
    static final class Biquad {
        final double b0, b1, b2, a1, a2;
        private double l1, l2, r1, r2;

        Biquad(double b0, double b1, double b2, double a0, double a1, double a2) {
            this.b0 = b0 / a0;
            this.b1 = b1 / a0;
            this.b2 = b2 / a0;
            this.a1 = a1 / a0;
            this.a2 = a2 / a0;
        }

        static Biquad bell(int rate, int freq, double db, double q) {
            double w = 2 * Math.PI * Math.min(freq, rate * 0.45) / rate;
            double a = Math.pow(10, db / 40);
            double alpha = Math.sin(w) / (2 * q);
            double c = -2 * Math.cos(w);
            return new Biquad(1 + alpha * a, c, 1 - alpha * a, 1 + alpha / a, c, 1 - alpha / a);
        }

        static Biquad bass(int rate, double db) {
            double w = 2 * Math.PI * 85 / rate;
            double a = Math.pow(10, db / 40);
            double c = Math.cos(w), t = Math.sqrt(2 * a) * Math.sin(w);
            double b = a + 1 - (a - 1) * c;
            double d = a + 1 + (a - 1) * c;
            return new Biquad(a * (b + t), 2 * a * (a - 1 - (a + 1) * c), a * (b - t),
                    d + t, -2 * (a - 1 + (a + 1) * c), d - t);
        }

        static Biquad highPass(int rate) {
            double w = 2 * Math.PI * 80 / rate;
            double c = Math.cos(w), a = Math.sin(w) / Math.sqrt(2);
            return new Biquad((1 + c) / 2, -1 - c, (1 + c) / 2, 1 + a, -2 * c, 1 - a);
        }

        void apply(Frame x) {
            double l = b0 * x.l + l1;
            l1 = b1 * x.l - a1 * l + l2;
            l2 = b2 * x.l - a2 * l;
            double r = b0 * x.r + r1;
            r1 = b1 * x.r - a1 * r + r2;
            r2 = b2 * x.r - a2 * r;
            x.l = l;
            x.r = r;
        }
    }

    static final class Delay {
        final float[] samples;
        int cursor;
        double filtered;

        Delay(int length) {
            samples = new float[Math.max(1, length)];
        }

        double exchange(double value) {
            double old = samples[cursor];
            samples[cursor] = (float) value;
            if (++cursor == samples.length) cursor = 0;
            return old;
        }
    }

}
