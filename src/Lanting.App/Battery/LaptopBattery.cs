using Lanting.App.Shell;
using Microsoft.UI.Dispatching;
using Windows.System.Power;

namespace Lanting.App.Battery;

internal sealed record LaptopBatteryState(int Percentage, bool PluggedIn);

internal sealed class LaptopBattery : IDisposable
{
    private readonly DispatcherQueue _dispatcher;

    public LaptopBattery()
    {
        _dispatcher = DispatcherQueue.GetForCurrentThread();
        PowerManager.RemainingChargePercentChanged += OnPowerChanged;
        PowerManager.PowerSupplyStatusChanged += OnPowerChanged;
        PowerManager.BatteryStatusChanged += OnPowerChanged;
        Refresh();
    }

    public event EventHandler? Changed;

    public LaptopBatteryState? Current { get; private set; }

    public void Dispose()
    {
        PowerManager.RemainingChargePercentChanged -= OnPowerChanged;
        PowerManager.PowerSupplyStatusChanged -= OnPowerChanged;
        PowerManager.BatteryStatusChanged -= OnPowerChanged;
    }

    private void OnPowerChanged(object? sender, object e) => _dispatcher.TryEnqueue(Refresh);

    private void Refresh()
    {
        try
        {
            LaptopBatteryState? next = null;
            if (PowerManager.BatteryStatus != BatteryStatus.NotPresent)
            {
                var percentage = Math.Clamp(PowerManager.RemainingChargePercent, 0, 100);
                var pluggedIn = PowerManager.PowerSupplyStatus != PowerSupplyStatus.NotPresent;
                next = new LaptopBatteryState(percentage, pluggedIn);
            }

            if (next == Current) return;

            Current = next;
            Changed?.Invoke(this, EventArgs.Empty);
        } catch (Exception ex)
        {
            StartupLog.Write($"Baterai laptop gagal dibaca: {ex.Message}");
        }
    }
}
