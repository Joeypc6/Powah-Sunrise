#version 330

// OrbModel's glow (Powah's energizing orb): energy_charge, added to the frame (Java's SRC_ALPHA, ONE blend) in the
// quad's colour (white). The face's uv stops just short of 1 so its last texel isn't wrapped to the first.
#include <minecraft:dynamictransforms.glsl>
#include <sunrise:pipeline_sprite.glsl>

in vec2 texCoord0;
in vec4 vertexColor;

out vec4 fragColor;

void main() {
    fragColor = sampleSprite(min(texCoord0, vec2(0.9999))) * vertexColor * ColorModulator;
}
