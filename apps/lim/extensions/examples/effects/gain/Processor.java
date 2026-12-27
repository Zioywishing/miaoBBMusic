package mbx.effect;

public final class Processor extends Base {
    @Override Stage build(int rate, float[] v) {
        return new Gain(v[0]*4,flag(v[1]));
    }

    private static final class Gain extends Stage {
        final double gain;
        Gain(double gain,float limit) { super(limit); this.gain=gain; }
        @Override void apply(Frame x,boolean stereo) { x.l*=gain; x.r*=gain; }
    }
}
