// The drawing of the shared 3D view (model3d.tsx, docs/plans/models-3d.md): three.js and its glTF loader, in a chunk
// of their own that loads only when a 3D model is on screen. The model comes as bytes — the panel fetched them, or the
// app's window got them through the panel — so nothing here reaches the network (a window has `connect-src 'none'`).

import {
    ACESFilmicToneMapping,
    Box3,
    DirectionalLight,
    HemisphereLight,
    Mesh,
    Object3D,
    PerspectiveCamera,
    SRGBColorSpace,
    Scene,
    Texture,
    Vector3,
    WebGLRenderer,
} from 'three';
import { GLTFLoader } from 'three/examples/jsm/loaders/GLTFLoader.js';
import { OrbitControls } from 'three/examples/jsm/controls/OrbitControls.js';

export interface Mounted {
    /** Back to the first view, turning by itself again. */
    reset: () => void;
    dispose: () => void;
}

/** Parse a `.glb` and draw it into `host`: a turn by itself until touched, a finger or the mouse turns, two fingers or
 *  the wheel zoom. Only draws while on screen. */
export async function mountModel(host: HTMLElement, bytes: ArrayBuffer): Promise<Mounted> {
    const gltf = await new GLTFLoader().parseAsync(bytes, '');
    const model: Object3D = gltf.scene;

    const renderer = new WebGLRenderer({ antialias: true, alpha: true, powerPreference: 'low-power' });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.outputColorSpace = SRGBColorSpace;
    renderer.toneMapping = ACESFilmicToneMapping;
    renderer.setClearColor(0x000000, 0);
    const canvas = renderer.domElement;
    canvas.style.display = 'block';
    canvas.style.width = '100%';
    canvas.style.height = '100%';
    canvas.style.touchAction = 'none';
    host.appendChild(canvas);

    const scene = new Scene();
    scene.add(new HemisphereLight(0xffffff, 0x8a8f99, 2.2));
    const key = new DirectionalLight(0xffffff, 2.4);
    key.position.set(3, 5, 4);
    scene.add(key);
    const rim = new DirectionalLight(0xffffff, 0.8);
    rim.position.set(-4, 2, -3);
    scene.add(rim);

    // Centred, the camera at a distance that fits the whole model, whatever its units.
    const box = new Box3().setFromObject(model);
    const size = box.getSize(new Vector3());
    const centre = box.getCenter(new Vector3());
    model.position.sub(centre);
    scene.add(model);
    const radius = Math.max(size.length() / 2, 1e-6);
    const camera = new PerspectiveCamera(35, 1, radius / 100, radius * 100);
    const distance = radius / Math.sin((35 / 2) * (Math.PI / 180));
    const home = new Vector3(1, 0.7, 1.2).normalize().multiplyScalar(distance * 1.05);
    camera.position.copy(home);

    const controls = new OrbitControls(camera, canvas);
    controls.enableDamping = true;
    controls.enablePan = false;
    controls.autoRotate = true;
    controls.autoRotateSpeed = 1.2;
    controls.minDistance = radius * 0.4;
    controls.maxDistance = radius * 8;
    const touched = (): void => {
        controls.autoRotate = false;
    };
    canvas.addEventListener('pointerdown', touched);
    canvas.addEventListener('wheel', touched, { passive: true });

    const fit = (): void => {
        const width = host.clientWidth || 1;
        const height = host.clientHeight || 1;
        renderer.setSize(width, height, false);
        camera.aspect = width / height;
        camera.updateProjectionMatrix();
    };
    fit();
    const resized = new ResizeObserver(fit);
    resized.observe(host);

    // Draw only while seen: a card scrolled away, a hidden tab cost nothing.
    let seen = true;
    let frame = 0;
    const loop = (): void => {
        frame = 0;
        if (!seen || document.hidden) return;
        controls.update();
        renderer.render(scene, camera);
        frame = requestAnimationFrame(loop);
    };
    const wake = (): void => {
        if (!frame && seen && !document.hidden) frame = requestAnimationFrame(loop);
    };
    const watched = new IntersectionObserver((entries) => {
        seen = entries.some((entry) => entry.isIntersecting);
        wake();
    });
    watched.observe(host);
    document.addEventListener('visibilitychange', wake);
    wake();

    return {
        reset: () => {
            camera.position.copy(home);
            controls.target.set(0, 0, 0);
            controls.autoRotate = true;
            wake();
        },
        dispose: () => {
            cancelAnimationFrame(frame);
            frame = 0;
            seen = false;
            resized.disconnect();
            watched.disconnect();
            document.removeEventListener('visibilitychange', wake);
            canvas.removeEventListener('pointerdown', touched);
            canvas.removeEventListener('wheel', touched);
            controls.dispose();
            model.traverse((object) => {
                if (object instanceof Mesh) {
                    object.geometry.dispose();
                    const materials = Array.isArray(object.material) ? object.material : [object.material];
                    for (const material of materials) {
                        for (const value of Object.values(material)) {
                            if (value instanceof Texture) value.dispose();
                        }
                        material.dispose();
                    }
                }
            });
            renderer.dispose();
            renderer.forceContextLoss();
            canvas.remove();
        },
    };
}
