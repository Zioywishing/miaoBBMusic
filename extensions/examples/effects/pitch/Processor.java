package mbx.effect;

public final class Processor extends Base {
    @Override Stage build(int rate, float[] v) {
        float shift=Math.round(24*v[0])-12 + (Math.round(20*v[1])-10)*.05f;
        return new Shift(rate,shift,new float[]{0,0,flag(v[2]),-20+8*v[3],1,flag(v[4])});
    }

    private static final class Leveler extends Stage {
        private static final double MAX_GAIN = Math.pow(10, 14.0 / 20);
        final Biquad highPass;
        final Frame detector = new Frame();
        final double target, smooth, attack, release;
        double power, gain = 1;

        Leveler(int rate, float[] p) {
            super(p[5]);
            highPass = p[2] >= 0.5 ? Biquad.highPass(rate) : null;
            target = Math.pow(10, p[3] / 20.0);
            smooth = 1 - Math.exp(-1 / (rate * 0.28));
            attack = 1 - Math.exp(-1 / (rate * 0.14));
            release = 1 - Math.exp(-1 / (rate * 0.45));
        }

        @Override
        void apply(Frame x, boolean stereo) {
            if (highPass == null) return;
            detector.l = x.l;
            detector.r = x.r;
            highPass.apply(detector);
            double energy = (detector.l * detector.l + detector.r * detector.r) * 0.5;
            if (energy >= 0.000016 || power >= 0.000016) {
                power = power == 0 ? energy : power + smooth * (energy - power);
                if (power >= 0.000016) {
                    double wanted = Math.min(MAX_GAIN, Math.max(1 / MAX_GAIN, target / Math.sqrt(power)));
                    gain += (wanted < gain ? attack : release) * (wanted - gain);
                }
            }
            x.l *= gain;
            x.r *= gain;
        }
    }

    // Two continuously moving delay taps, a half-window apart. The Hann
    // crossfade suppresses the wrap point while preserving stereo phase.
    private static final class Shift extends Stage {
        final Leveler leveler;
        final double[][] history;
        final int span;
        final double delta;
        int head;
        double phase;
        Shift(int rate,float semitones,float[] options) {
            super(options[5]);
            leveler=new Leveler(rate,options);
            span=Math.max(64,Math.round(rate*.052f));
            history=new double[2][span+4];
            delta=(1.-Math.pow(2.,semitones/12.))/span;
        }
        double tap(double[] data,double t) {
            double i=head-1.-t*span;
            if (i<0) i+=data.length;
            int a=(int)i,b=a+1==data.length?0:a+1;
            return data[a]+(data[b]-data[a])*(i-a);
        }
        @Override void apply(Frame x,boolean stereo) {
            if(delta!=0) {
                history[0][head]=x.l;
                history[1][head]=x.r;
                double w=.5-.5*Math.cos(phase*2*Math.PI);
                double other=phase>=.5 ? phase-.5 : phase+.5;
                x.l=w*tap(history[0],phase)+(1-w)*tap(history[0],other);
                x.r=w*tap(history[1],phase)+(1-w)*tap(history[1],other);
                if(++head==history[0].length) head=0;
                phase+=delta;
                phase-=Math.floor(phase);
            }
            leveler.apply(x,stereo);
        }
    }
}
