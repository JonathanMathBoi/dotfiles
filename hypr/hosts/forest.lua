hl.monitor({
  output = 'DP-5',
  mode = '3440x1440@144',
  position = '0x0',
  scale = 1,
  vrr = 0,
})

hl.monitor({
  output = 'DP-3',
  mode = '2560x1440@100',
  position = '3440x0',
  scale = 1,
})

local streamOutput = 'SUNSHINE'

hl.monitor({
  output = streamOutput,
  mode = '1920x1200@60',
  position = '6000x0',
  scale = 1,
})

hl.workspace_rule({
  workspace = 'name:stream',
  monitor = streamOutput,
  default = true,
  persistent = true,
})

hl.on('hyprland.start', function()
  hl.exec_cmd('hyprctl output create headless ' .. streamOutput)
end)

hl.on('monitor.added', function(monitor)
  if monitor.name == streamOutput then
    hl.exec_cmd('systemctl --user start sunshine.service')
  end
end)

require('layouts.dwindle')
