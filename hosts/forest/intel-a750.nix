{ pkgs, ... }:

{
  # Force i915 driver for A750 for VR compat
  boot.kernelParams = [
    "xe.force_probe=!5690"
    "i915.force_probe=5690"
    "i915.enable_guc=3"
  ];

  hardware.graphics = {
    enable = true;
    enable32Bit = true;
    extraPackages = with pkgs; [
      vpl-gpu-rt
      intel-media-driver
      intel-compute-runtime
    ];
  };

  environment.systemPackages = with pkgs; [
    intel-gpu-tools
    clinfo
  ];

  environment.variables.ONEAPI_DEVICE_SELECTOR = "level_zero:0";
}
