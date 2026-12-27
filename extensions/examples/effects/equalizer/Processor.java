package mbx.effect;

import java.util.ArrayList;

public final class Processor extends Base {
    @Override Stage build(int rate, float[] v) {
        float[] p = new float[14];
        for (int i=0;i<10;i++) p[i]=Math.round(v[i]*48)*.5f-12;
        p[10]=100*v[10]; p[11]=200*v[11]; p[13]=flag(v[12]);
        return new Equalizer(rate,p);
    }

    private static final class Equalizer extends Stage {
        static final int[] HZ = {31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000};
        final Biquad[] bands;
        final double width;

        Equalizer(int rate, float[] p) {
            super(p[13]);
            ArrayList<Biquad> filters = new ArrayList<>();
            for (int i = 0; i < HZ.length; i++) {
                if (p[i] != 0) filters.add(Biquad.bell(rate, HZ[i], p[i], 1.4));
            }
            if (p[10] != 0) filters.add(Biquad.bass(rate, p[10] * 0.09));
            bands = filters.toArray(new Biquad[0]);
            width = p[11] / 100.0;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            for (Biquad filter : bands) filter.apply(x);
            if (stereo && width != 1) {
                double mid = 0.5 * (x.l + x.r);
                double side = 0.5 * (x.l - x.r) * width;
                x.l = mid + side;
                x.r = mid - side;
            }
        }
    }

}
