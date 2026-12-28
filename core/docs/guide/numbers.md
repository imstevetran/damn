---
title: Numbers, money and bits
description: Int and Float, math, exact big numbers and decimals for money, bit operations, rounding
modules: math, bits, big.parse, big.of, big.decimal, big.decimalOf
---

# Numbers, money and bits

- An `Int` is exact up to 2^53 on every target. Dividing two Ints gives an Int, cut toward zero. Make one side a Float (`n.toFloat()`) for a fraction.
- `math.round` rounds halves away from zero, the same on every target.
- Past 2^53, use the `big` module (no import): `big.parse("123456789012345678901234567890")` and `big.of(2).pow(200)` are whole numbers of any size.
- For money, `big.decimal("19.99")` is an exact decimal, so 0.1 + 0.2 is 0.3. It gives `nil` for text that isn't a number. `pow` and `div` can throw.
- There are no bit operators. Use:
  - `bits.and`, `bits.or`, `bits.xor` and `bits.not`;
  - `bits.shiftLeft` and `bits.shiftRight`;
  - `bits.signed(value, 16)` for a signed register.

```elysium
func main() throws {
    print(7 / 2)
    print(7.toFloat() / 2.0)
    print(math.round(2.5) + " " + math.round(-2.5))
    let huge = big.of(2).pow(100)
    print(huge.toString())
    let price = big.decimal("19.99")
    if price != nil {
        print(price.times(big.decimalOf(3)).round(2, "halfUp").toString())
    }
    print(bits.and(12, 10) + " " + bits.shiftLeft(1, 4))
}
```
