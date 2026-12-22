# Why each stored picture is what it is

- `actual-size-center`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `actual-size-corner`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `eight-times-stripes`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `fitted`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `quarter-size`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `two-thirds-bottom-right`: first version, each picture looked at: frame, stripes, ramp, checkerboard under the hole, and the pan limits are as intended
- `quarter-size`: transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
- `actual-size-center`: transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
- `fitted`: below 100% each device pixel averages what it covers, so the stripes are an even gray without aliasing; the canvas keeps its subpixel position, its first row and column those whose centers lie on it, so both borders show where a stretched layer draws them; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them
- `two-thirds-bottom-right`: the canvas's last column averages the part of the image it covers; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them
