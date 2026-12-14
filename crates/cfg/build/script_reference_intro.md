# Script reference

Every function a pipeline script (the **Script** step) can call, with its settings,
defaults and allowed values.

## How a script is built

A script is written in a subset of Python and builds a part of the pipeline. `import
evanalyzer as eva` gives it the commands, one function each. A command works on the current
image and makes its result the current one, so commands written below each other run one
after the other, like steps.

```python
import evanalyzer as eva

size = eva.param(5)  # a setting of the step

raw = eva.image()
eva.gaussian_blur(kernel_size=size)
eva.threshold(thresholds=[{"method": "otsu", "segmentation_class": 1}])
eva.connected_components(min_size=5)
eva.extract_objects(class_mapping=[{"segmentation_class": 1, "object_class": 1}])

eva.set_image(raw)  # the next command works on the image from before the blur
eva.gaussian_blur(kernel_size=3)
```

- Settings are keyword arguments. One that is left out has its default.
- `img`, the first argument of every command, is the image it works on, if that isn't the
  current one: `eva.gaussian_blur(raw)`.
- A setting marked "Only with …" can only be given if that choice is made in the same call.
- The unit of a size is `"px"`, `"nm"` or `"um"` (µm). The ranges below are for pixels: in nm
  the largest value is 1000 times as big, in µm a size can be as small as 0.001.
- `id` names the measurements of a command in the results. Left out, it is named after the
  command, in the order of the script (`threshold_script_01`).
- A list setting takes a list of dicts. Its keys are listed below the settings of the
  command.
- Two images can be combined with `+`, `-`, `*` and `/`: `smooth - background`.
- The script runs once, before any image is opened. Loops, conditions and functions work, but
  not with pixels or measured values: `if img > 10` is an error.

## Functions besides the commands

### Images

| Function | Description |
|---|---|
| `eva.image()` | The current image: what the next command works on. |
| `eva.set_image(img)` | Makes an earlier image the current one, the input of the next command. |
| `eva.show(img, label='')` | Shows an image in the editor's preview. Does nothing in an analysis. |

### Settings of the step

They make a value a setting of the Script step in the app. They must stand at the top level
of the script, with a plain value as default. The setting is named like the variable, or
by `name`.

| Function | Description |
|---|---|
| `eva.param(default, name=None)` | A number, decimal, bool or text, depending on the default. |
| `eva.param_class(default, name=None)` | An object class (-1: none). |
| `eva.param_channel(default, name=None)` | A channel. |
| `eva.param_choice(default, options, name=None)` | One of a list of texts: `eva.param_choice("otsu", ["otsu", "li"])`. |

### Modules

| Function | Description |
|---|---|
| `eva.use_module(module, img=None, **settings)` | Runs a module of the project, by its name, with its settings as keywords: `eva.use_module("Nuclei", channel=0)`. |

### `math` and `statistics`

`import math` and `import statistics` work as in Python, with these functions:

- **math:** `sqrt`, `exp`, `expm1`, `log`, `log10`, `log2`, `log1p`, `pow`, `fabs`, `sin`,
  `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `sinh`, `cosh`, `tanh`, `asinh`, `acosh`,
  `atanh`, `degrees`, `radians`, `copysign`, `fmod`, `hypot`, `dist`, `floor`, `ceil`,
  `trunc`, `modf`, `isnan`, `isinf`, `isfinite`, `isclose`, `fsum`, `prod`, `gcd`, `lcm`,
  `factorial`, `comb`, `perm`, and the constants `pi`, `e`, `tau`, `inf` and `nan`
- **statistics:** `mean`, `fmean`, `median`, `median_low`, `median_high`, `mode`,
  `multimode`, `variance`, `pvariance`, `stdev`, `pstdev`, `quantiles`
