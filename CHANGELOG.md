# Changelog

## 0.2.0 - 2027-01-02


#### Features

- **studio:** export chosen elements to a .tsra
- **studio:** choose the captures folder
- **notice:** turn a step picture with Alt and drag
- **web:** hide the header of an embedded studio page
- **studio:** edit the new settings in the panel and timeline
- **studio:** edit the continuous sky, its moon and night lamps

#### Fixes

- **studio:** keep full turns, aim clicks and the aimed point
- **studio:** call the setting a stage everywhere
- **studio:** stop camera icons flickering during playback
- **web:** fall back to WebGL2 when WebGPU gives no device

### Engine

#### Features

- **render:** draw chrome, metal, pearl and rubber finishes
- **player:** let lights and compositions travel apart from the stage
- **stage:** add parking, race circuit, sky and space settings
- **stage:** add one sky for every hour, with a moon and night lamps

#### Fixes

- **render:** keep decor objects out of the camera collision
- **stage:** paint the trail on the ground
- **web:** add the parts of the finishes model to the demo library
- **player:** keep a camera moved while looked through
- **render:** keep the whole model in the sun's shadow map
- **web:** fall back to WebGL2 when WebGPU gives no device

### Core

#### Features

- **core:** describe the surface of each LDraw finish

#### Fixes

- **core:** draw the geometry a sub-model holds in its own lines
