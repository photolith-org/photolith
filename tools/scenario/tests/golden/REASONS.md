# Why each stored picture is what it is

- `fitted`: first version: the 600x400 test image fitted into 320x240 at 53%, centered, gray surround above and below
- `zoomed`: first version: one zoom step in, 53% to 67%, about (80, 60); canvas left edge 20 px outside the view, top edge 2 px inside
- `panned`: first version: three pans of (-20, -15) after the zoom; canvas spans x -80 to 320, bottom edge at row 224 with the surround below
- `fitted`: around the canvas the theme's view surface, not a fixed mid-gray
- `zoomed`: around the canvas the theme's view surface, not a fixed mid-gray
- `panned`: around the canvas the theme's view surface, not a fixed mid-gray
- `stepped-up-from-the-corner`: first version: the 600x400 test image at 100% in 320x240, its bottom-right corner in the view's, then ten pixels up; the view shows x 280 to 600 and y 150 to 390
- `fitted`: below 100% each device pixel averages what it covers, so the stripes are an even gray without aliasing; the canvas keeps its subpixel position, so its edges lie where a stretched layer draws them; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
- `stepped-up-from-the-corner`: below 100% each device pixel averages what it covers, so the stripes are an even gray without aliasing; the canvas keeps its subpixel position, so its edges lie where a stretched layer draws them; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
- `zoomed`: below 100% each device pixel averages what it covers; the canvas keeps its subpixel position, so its top edge lies where a stretched layer draws it; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
- `panned`: the canvas keeps the subpixel position of the zoom before the pans, so its right and bottom edges lie where a stretched layer draws them; transparent pixels are laid over the checkerboard once premultiplied, as a presenter lays them, which moves some by one
