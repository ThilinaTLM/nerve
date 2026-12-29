// Three captures as solid objects: two desktop windows and a phone.
// 1 unit is 180 px of a 2880x1800 desktop capture. `theme.js` is written by render.py.
import { settings } from "./theme.js";

const T = settings();
const S = C.scene;
S.render.engine = "CYCLES";
S.cycles.samples = 128;
S.cycles.use_denoising = true;
S.render.film_transparent = true;
S.render.resolution_x = 2400;
S.render.resolution_y = 1350;
S.render.resolution_percentage = 100;
S.render.image_settings.color_mode = "RGBA";
S.view_settings.view_transform = "Standard";

const linear = (hex) => [
  ...[1, 3, 5].map((i) => {
    const c = parseInt(hex.slice(i, i + 2), 16) / 255;
    return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  }),
  1,
];

const world = D.worlds.new("World");
S.world = world;
world.use_nodes = true;
const sky = world.node_tree.nodes.get("Background");
sky.inputs.get("Color").default_value = [1, 0.94, 0.88, 1];
sky.inputs.get("Strength").default_value = T.world;

function solid(name, colour, metallic, roughness) {
  const material = D.materials.new(name);
  material.use_nodes = true;
  const shader = material.node_tree.nodes.get("Principled BSDF");
  shader.inputs.get("Base Color").default_value = linear(colour);
  shader.inputs.get("Metallic").default_value = metallic;
  shader.inputs.get("Roughness").default_value = roughness;
  return material;
}

// The capture, mostly lit by itself so that its colours stay the app's.
function screen(path) {
  const material = D.materials.new("Screen");
  material.use_nodes = true;
  const nodes = material.node_tree;
  const shader = nodes.nodes.get("Principled BSDF");
  const picture = nodes.nodes.new("ShaderNodeTexImage");
  picture.image = D.images.load(path);
  picture.interpolation = "Cubic";
  nodes.links.new(
    picture.outputs.get("Color"),
    shader.inputs.get("Base Color"),
  );
  nodes.links.new(
    picture.outputs.get("Color"),
    shader.inputs.get("Emission Color"),
  );
  shader.inputs.get("Emission Strength").default_value = T.emit;
  shader.inputs.get("Roughness").default_value = 0.45;
  shader.inputs.get("Specular IOR Level").default_value = 0.2;
  return material;
}

// A rounded slab. A picture in `front` fills its whole front.
function slab(name, w, h, radius, depth, front, side) {
  const outline = [];
  const corners = [
    [w / 2 - radius, h / 2 - radius, 0],
    [radius - w / 2, h / 2 - radius, 90],
    [radius - w / 2, radius - h / 2, 180],
    [w / 2 - radius, radius - h / 2, 270],
  ];
  for (const [x, y, from] of corners) {
    for (let i = 0; i <= 14; i++) {
      const a = ((from + (90 * i) / 14) * Math.PI) / 180;
      outline.push([x + radius * Math.cos(a), y + radius * Math.sin(a)]);
    }
  }
  const n = outline.length;
  const bevel = Math.min(0.03, depth / 4);
  const inset = ([x, y]) => [
    x * (1 - (2 * bevel) / w),
    y * (1 - (2 * bevel) / h),
  ];
  const points = [
    ...outline.map((p) => [...inset(p), 0]),
    ...outline.map((p) => [...p, -bevel]),
    ...outline.map((p) => [...p, bevel - depth]),
    ...outline.map((p) => [...inset(p), -depth]),
  ];
  const ring = Array.from({ length: n }, (_, i) => i);
  const faces = [ring];
  for (let k = 0; k < 3; k++) {
    for (const i of ring) {
      const j = (i + 1) % n;
      faces.push([k * n + i, (k + 1) * n + i, (k + 1) * n + j, k * n + j]);
    }
  }
  faces.push(ring.map((i) => 4 * n - 1 - i));
  const mesh = D.meshes.new(name);
  mesh.from_pydata(points, [], faces);
  mesh.update();
  const uv = [];
  for (const loop of mesh.loops) {
    const [x, y] = points[loop.vertex_index];
    uv.push(x / w + 0.5, y / h + 0.5);
  }
  mesh.uv_layers.new({ name: "UV" }).data.foreach_set("uv", uv);
  mesh.materials.append(front);
  mesh.materials.append(side);
  mesh.polygons.foreach_set(
    "material_index",
    faces.map((_, i) => (i === 0 ? 0 : 1)),
  );
  const object = D.objects.new(name, mesh);
  C.collection.objects.link(object);
  return object;
}

const place = (object, [x, y, z], [rx, ry, rz]) => {
  object.location = [x, y, z];
  object.rotation_euler = [rx, ry, rz].map((v) => (v * Math.PI) / 180);
};

const coral = solid("Coral", "#d97757", 0.7, 0.3);
const frame = solid("Frame", T.frame, 0.6, 0.35);
const violet = solid("Violet", "#8f7bf0", 0.6, 0.32);

place(
  slab("Back", 16, 10, 0.16, 0.3, screen(T.back), violet),
  [5.1, 1.75, -3.4],
  [0, -15, 0],
);
place(
  slab("Front", 16, 10, 0.16, 0.34, screen(T.front), coral),
  [-2.6, -0.35, 0],
  [0, 12, 0],
);

const phone = [4.2, 4.2 * (2532 / 1170)];
const at = [7.4, -1.35, 2.6];
const turn = [0, -14, -3];
const body = slab(
  "Phone",
  phone[0] + 0.3,
  phone[1] + 0.3,
  0.62,
  0.42,
  frame,
  frame,
);
const glass = slab(
  "Phone screen",
  ...phone,
  0.48,
  0.03,
  screen(T.phone),
  frame,
);
place(body, at, turn);
glass.parent = body;
glass.location = [0, 0, 0.034];

function light(name, from, size, power, colour) {
  const lamp = D.lights.new(name, "AREA");
  lamp.size = size;
  lamp.energy = power;
  lamp.color = linear(colour).slice(0, 3);
  const object = D.objects.new(name, lamp);
  object.location = from;
  object.rotation_euler = Vector(from)
    .mul(-1)
    .to_track_quat("-Z", "Y")
    .to_euler();
  C.collection.objects.link(object);
}
light("Key", [-8, 10, 14], 9, T.key, "#ffe9d6");
light("Rim", [15, -6, 5], 5, T.key * 0.8, "#ff9a6b");
light("Fill", [-14, -6, 6], 6, T.key * 0.4, "#a79bff");

const lens = D.cameras.new("Camera");
lens.lens = 60;
const camera = D.objects.new("Camera", lens);
C.collection.objects.link(camera);
S.camera = camera;
camera.location = [1.5, 1.6, 44];
camera.rotation_euler = [(-2 * Math.PI) / 180, 0, 0];
return { objects: D.objects.length };
