# Math gallery

Widen the pane to see stacked fractions. Narrow it to see compact notation.
Press **r** to compare with the source. Focus a display equation with **Tab**
and press **y** to copy the LaTeX.

Inline math stays in the sentence, as in $E = mc^2$ and $\alpha + \beta = \pi$.

$$x = \frac{-b \pm \sqrt{b^2 - 4ac}}{2a}$$

$$\sum_{k=1}^n k = \frac{n(n+1)}{2}$$

```math
A = \begin{bmatrix}1 & 20 \\ 300 & 4\end{bmatrix}
```

## GitHub syntax

Compare the two inline forms. They should look the same.

- Standard inline math is $\sqrt{3x-1}+(1+x)^2$.
- Backtick-delimited math is $`\sqrt{3x-1}+(1+x)^2`$.

**Cauchy–Schwarz inequality**\
$$\left( \sum_{k=1}^n a_k b_k \right)^2 \leq \left( \sum_{k=1}^n a_k^2 \right) \left( \sum_{k=1}^n b_k^2 \right)$$

The same expression in a math fence should look identical.

```math
\left( \sum_{k=1}^n a_k b_k \right)^2 \leq \left( \sum_{k=1}^n a_k^2 \right) \left( \sum_{k=1}^n b_k^2 \right)
```

## Nested expressions and alignment

$$
f(x) = \sqrt{\frac{1+x^2}{1-x^2}}
$$

$$\int_{0}^{1} x^2\,dx = \frac{1}{3}$$

```math
\begin{aligned}
a + b &= 10 \\
a - b &= 4
\end{aligned}
```

$$P = \begin{pmatrix}\frac{1}{2} & 0 \\ 0 & \frac{1}{3}\end{pmatrix}$$

## Literal dollars and code

Split <span>$</span>100 using $100/2$. A dollar inside math looks like $`\sqrt{\$4}`$.

Prices should stay intact at $5 and $10. So should `$x^2$` in inline code.

```text
This block should stay literal.
$$\frac{1}{2}$$
```

An unknown command should stay readable as LaTeX.

$$\unknown{x}$$

## Table cells

| Quantity | Formula |
| --- | --- |
| Area of a circle | $\pi r^2$ |
| Circumference | $2\pi r$ |
| Hypotenuse | $\sqrt{a^2+b^2}$ |
