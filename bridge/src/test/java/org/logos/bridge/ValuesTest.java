package org.logos.bridge;

import static org.junit.jupiter.api.Assertions.assertEquals;

import java.util.Map;
import org.junit.jupiter.api.Test;

class ValuesTest {
    @Test
    void numbersJsonCannotHoldGoOutAsDisplayText() {
        assertEquals(Map.of("display", "NaN"), Values.toJson(Double.NaN));
        assertEquals(Map.of("display", "Infinity"), Values.toJson(Double.POSITIVE_INFINITY));
        assertEquals(Map.of("display", "-Infinity"), Values.toJson(Double.NEGATIVE_INFINITY));
        assertEquals(1.5, Values.toJson(1.5));
    }
}
